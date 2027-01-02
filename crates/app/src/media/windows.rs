//! Windows: the media flyout (title, author, cover, timeline) and play
//! controls on the taskbar thumbnail that shows when hovering the app's
//! taskbar button.
use super::{Command, NowPlaying};
use ::windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
        SystemMediaTransportControls, SystemMediaTransportControlsButton,
        SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::{StorageFile, Streams::RandomAccessStreamReference},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
            DeleteObject,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::{
            Shell::{
                DefSubclassProc, ITaskbarList3, SetWindowSubclass, THB_FLAGS, THB_ICON,
                THB_TOOLTIP, THBF_ENABLED, THBF_HIDDEN, THUMBBUTTON, TaskbarList,
            },
            WindowsAndMessaging::{
                CreateIconIndirect, DestroyIcon, GetSystemMetrics, HICON, ICONINFO,
                RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND,
            },
        },
    },
    core::{HSTRING, Interface, w},
};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicIsize, Ordering},
    },
};

/// A thumbnail button was clicked (the high word of `WM_COMMAND`'s wParam).
const THBN_CLICKED: usize = 0x1800;
const BUTTON_BACK: u32 = 1;
const BUTTON_PLAY: u32 = 2;
const BUTTON_FORWARD: u32 = 3;
const SUBCLASS_ID: usize = 0x4241_4D50;

/// The window whose taskbar button has the play controls. Explorer drops
/// them when it restarts; then this resets and they are added again.
static BUTTONS_ON: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

#[derive(Default)]
struct State {
    /// The main window.
    hwnd: isize,
    taskbar: Option<ITaskbarList3>,
    icons: Option<Icons>,
    /// What the thumbnail buttons show: `Some(playing)`, or hidden.
    buttons: Option<Option<bool>>,
    session: Option<Session>,
}

/// The flyout entry of the player now open.
struct Session {
    controls: SystemMediaTransportControls,
    pressed: i64,
    seek: i64,
    /// Title, artist, book, author and cover last shown.
    shown: Option<DisplayItem>,
    /// The cover's thumbnail, opened once per cover: the title changes at
    /// every chapter, and opening the file waits on a worker thread.
    thumbnail: Option<(PathBuf, Option<RandomAccessStreamReference>)>,
}

#[derive(PartialEq)]
struct DisplayItem {
    title: String,
    artist: String,
    book: String,
    author: String,
    cover: Option<PathBuf>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.controls.RemoveButtonPressed(self.pressed);
        let _ = self
            .controls
            .RemovePlaybackPositionChangeRequested(self.seek);
    }
}

/// Puts play controls on `window`'s taskbar thumbnail once something plays.
pub(crate) fn attach_window(window: &gpui_kit::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get();
    button_created_message();
    // SAFETY: the window belongs to this thread and outlives the subclass,
    // which Windows removes when the window is destroyed.
    unsafe {
        let _ = SetWindowSubclass(HWND(hwnd as _), Some(subclass), SUBCLASS_ID, 0);
    }
    STATE.with_borrow_mut(|state| {
        state.hwnd = hwnd;
        state.buttons = None;
    });
}

fn button_created_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: a constant string.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) })
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_COMMAND && (wparam.0 >> 16) & 0xffff == THBN_CLICKED {
        let command = match (wparam.0 & 0xffff) as u32 {
            BUTTON_BACK => Some(Command::Skip(-30.)),
            BUTTON_PLAY => Some(Command::Toggle),
            BUTTON_FORWARD => Some(Command::Skip(30.)),
            _ => None,
        };
        if let Some(command) = command {
            super::send(command);
            return LRESULT(0);
        }
    }
    if message == button_created_message() {
        BUTTONS_ON.store(0, Ordering::Relaxed);
    }
    // SAFETY: passes the message on unchanged.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Follows the player now open, whose flyout entry the app drives.
pub(super) fn set_controls(controls: Option<SystemMediaTransportControls>) {
    STATE.with_borrow_mut(|state| {
        let same = match (&state.session, &controls) {
            (Some(session), Some(controls)) => session.controls.as_raw() == controls.as_raw(),
            (None, None) => true,
            _ => false,
        };
        if !same {
            state.session = controls.and_then(|controls| start_session(controls).ok());
        }
    });
}

fn start_session(controls: SystemMediaTransportControls) -> ::windows::core::Result<Session> {
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    // Next and previous skip or change chapter, as chosen in Settings.
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    controls.SetIsFastForwardEnabled(true)?;
    controls.SetIsRewindEnabled(true)?;
    let pressed = controls.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(|_, args| {
        if let Some(args) = args.as_ref() {
            let command = match args.Button()? {
                SystemMediaTransportControlsButton::Play => Some(Command::Play),
                SystemMediaTransportControlsButton::Pause
                | SystemMediaTransportControlsButton::Stop => Some(Command::Pause),
                SystemMediaTransportControlsButton::Next => Some(Command::Track { forward: true }),
                SystemMediaTransportControlsButton::Previous => {
                    Some(Command::Track { forward: false })
                }
                SystemMediaTransportControlsButton::FastForward => Some(Command::Skip(30.)),
                SystemMediaTransportControlsButton::Rewind => Some(Command::Skip(-30.)),
                _ => None,
            };
            if let Some(command) = command {
                super::send(command);
            }
        }
        Ok(())
    }))?;
    let seek = controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        PlaybackPositionChangeRequestedEventArgs,
    >::new(|_, args| {
        if let Some(args) = args.as_ref() {
            let position = args.RequestedPlaybackPosition()?;
            super::send(Command::SeekTo(position.Duration as f64 / 10_000_000.));
        }
        Ok(())
    }))?;
    Ok(Session {
        controls,
        pressed,
        seek,
        shown: None,
        thumbnail: None,
    })
}

fn time(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds.max(0.) * 10_000_000.) as i64,
    }
}

pub(super) fn update(now: &NowPlaying, _seeked: bool) {
    STATE.with_borrow_mut(|state| {
        if let Some(session) = &mut state.session {
            let _ = update_session(session, now);
        }
        sync_buttons(state, Some(now.playing));
    });
}

pub(super) fn clear() {
    STATE.with_borrow_mut(|state| {
        state.session = None;
        sync_buttons(state, None);
    });
}

fn update_session(session: &mut Session, now: &NowPlaying) -> ::windows::core::Result<()> {
    let controls = &session.controls;
    controls.SetPlaybackStatus(if now.playing {
        MediaPlaybackStatus::Playing
    } else {
        MediaPlaybackStatus::Paused
    })?;
    let item = DisplayItem {
        title: now.title.clone(),
        artist: now.artist.clone(),
        book: now.book.clone(),
        author: now.author.clone(),
        cover: now.cover.clone(),
    };
    if session.shown.as_ref() != Some(&item) {
        let display = controls.DisplayUpdater()?;
        display.SetType(MediaPlaybackType::Music)?;
        let music = display.MusicProperties()?;
        music.SetTitle(&HSTRING::from(&now.title))?;
        music.SetArtist(&HSTRING::from(&now.artist))?;
        // Extras: the title and artist still show if these are refused.
        let _ = music.SetAlbumTitle(&HSTRING::from(&now.book));
        let _ = music.SetAlbumArtist(&HSTRING::from(&now.author));
        if let Some(cover) = &now.cover {
            if session
                .thumbnail
                .as_ref()
                .is_none_or(|(path, _)| path != cover)
            {
                session.thumbnail = Some((cover.clone(), thumbnail(cover.clone())));
            }
            if let Some((_, Some(thumbnail))) = &session.thumbnail {
                display.SetThumbnail(thumbnail)?;
            }
        }
        display.Update()?;
        session.shown = Some(item);
    }
    let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
    timeline.SetStartTime(time(0.))?;
    timeline.SetMinSeekTime(time(0.))?;
    timeline.SetEndTime(time(now.duration))?;
    timeline.SetMaxSeekTime(time(now.duration))?;
    timeline.SetPosition(time(now.position))?;
    controls.UpdateTimelineProperties(&timeline)?;
    Ok(())
}

/// The cover as a flyout thumbnail. Opening the file is asynchronous, so it
/// waits on a worker thread rather than on the window's.
fn thumbnail(path: PathBuf) -> Option<RandomAccessStreamReference> {
    std::thread::spawn(move || {
        // SAFETY: paired with RoUninitialize below on success.
        let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        let result = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
            .and_then(|operation| operation.get())
            .and_then(|file| RandomAccessStreamReference::CreateFromFile(&file))
            .ok();
        if initialized {
            // SAFETY: this thread initialized it above.
            unsafe { RoUninitialize() };
        }
        result
    })
    .join()
    .ok()
    .flatten()
}

/// Shows back, play or pause, and forward under the thumbnail, or hides them.
fn sync_buttons(state: &mut State, playing: Option<bool>) {
    if state.hwnd == 0 {
        return;
    }
    if state.taskbar.is_none() {
        // SAFETY: plain COM creation on the window's thread.
        state.taskbar = unsafe {
            CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        }
        .ok()
        .filter(|taskbar| unsafe { taskbar.HrInit() }.is_ok());
    }
    let Some(taskbar) = state.taskbar.clone() else {
        return;
    };
    let light = light_taskbar();
    if state
        .icons
        .as_ref()
        .is_none_or(|icons| icons.light != light)
    {
        state.icons = Icons::new(light);
        state.buttons = None;
    }
    let Some(icons) = &state.icons else {
        return;
    };
    let buttons = icons.buttons(playing);
    let hwnd = HWND(state.hwnd as _);
    if BUTTONS_ON.load(Ordering::Relaxed) != state.hwnd {
        // Buttons can be added once per taskbar button, and not before
        // the window has one; until then this retries on each update.
        if playing.is_some() && unsafe { taskbar.ThumbBarAddButtons(hwnd, &buttons) }.is_ok() {
            BUTTONS_ON.store(state.hwnd, Ordering::Relaxed);
            state.buttons = Some(playing);
        }
        return;
    }
    if state.buttons != Some(playing)
        && unsafe { taskbar.ThumbBarUpdateButtons(hwnd, &buttons) }.is_ok()
    {
        state.buttons = Some(playing);
    }
}

/// Whether the taskbar (and so the thumbnail's toolbar) uses the light theme.
fn light_taskbar() -> bool {
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the out pointers are valid for a DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut size),
        )
    };
    status.is_ok() && value != 0
}

#[derive(Clone, Copy)]
enum Glyph {
    Back,
    Play,
    Pause,
    Forward,
}

impl Glyph {
    /// Convex shapes in a unit square, y down.
    fn shapes(self) -> Vec<Vec<(f32, f32)>> {
        let bar =
            |left: f32, right: f32| vec![(left, 0.2), (right, 0.2), (right, 0.8), (left, 0.8)];
        match self {
            Self::Play => vec![vec![(0.3, 0.18), (0.82, 0.5), (0.3, 0.82)]],
            Self::Pause => vec![bar(0.26, 0.42), bar(0.58, 0.74)],
            Self::Back => vec![
                vec![(0.5, 0.25), (0.5, 0.75), (0.12, 0.5)],
                vec![(0.88, 0.25), (0.88, 0.75), (0.5, 0.5)],
            ],
            Self::Forward => vec![
                vec![(0.12, 0.25), (0.5, 0.5), (0.12, 0.75)],
                vec![(0.5, 0.25), (0.88, 0.5), (0.5, 0.75)],
            ],
        }
    }
}

fn inside(shape: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut sign = 0f32;
    for (index, &(ax, ay)) in shape.iter().enumerate() {
        let (bx, by) = shape[(index + 1) % shape.len()];
        let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
        if cross != 0. {
            if sign != 0. && cross.signum() != sign {
                return false;
            }
            sign = cross.signum();
        }
    }
    true
}

/// Coverage of `glyph` per pixel of a `side`-pixel square, 0 to 255.
fn rasterize(glyph: Glyph, side: usize) -> Vec<u8> {
    const SAMPLES: usize = 4;
    let shapes = glyph.shapes();
    let mut alpha = vec![0u8; side * side];
    for py in 0..side {
        for px in 0..side {
            let mut hits = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / side as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / side as f32;
                    if shapes.iter().any(|shape| inside(shape, x, y)) {
                        hits += 1;
                    }
                }
            }
            alpha[py * side + px] = (hits * 255 / (SAMPLES * SAMPLES)) as u8;
        }
    }
    alpha
}

fn make_icon(glyph: Glyph, side: usize, light: bool) -> Option<HICON> {
    let ink = if light { 0x1a } else { 0xff };
    let alpha = rasterize(glyph, side);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a top-down 32-bit DIB of side² pixels, filled before use; the
    // bitmaps are freed once the icon has copied them.
    unsafe {
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), side * side * 4);
        for (pixel, alpha) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
            pixel.copy_from_slice(&[ink, ink, ink, alpha]);
        }
        let mask_bits = vec![0u8; side.div_ceil(16) * 2 * side];
        let mask = CreateBitmap(
            side as i32,
            side as i32,
            1,
            1,
            Some(mask_bits.as_ptr().cast()),
        );
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

struct Icons {
    light: bool,
    back: HICON,
    play: HICON,
    pause: HICON,
    forward: HICON,
}

impl Icons {
    fn new(light: bool) -> Option<Self> {
        // SAFETY: no arguments.
        let side = usize::try_from(unsafe { GetSystemMetrics(SM_CXSMICON) })
            .ok()
            .filter(|side| *side > 0)
            .unwrap_or(16);
        Some(Self {
            light,
            back: make_icon(Glyph::Back, side, light)?,
            play: make_icon(Glyph::Play, side, light)?,
            pause: make_icon(Glyph::Pause, side, light)?,
            forward: make_icon(Glyph::Forward, side, light)?,
        })
    }

    fn buttons(&self, playing: Option<bool>) -> [THUMBBUTTON; 3] {
        let flags = if playing.is_some() {
            THBF_ENABLED
        } else {
            THBF_HIDDEN
        };
        let button = |id: u32, icon: HICON, tip: &str| {
            let mut button = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                hIcon: icon,
                dwFlags: flags,
                ..Default::default()
            };
            for (slot, unit) in button.szTip.iter_mut().zip(tip.encode_utf16()) {
                *slot = unit;
            }
            button
        };
        let (play_icon, play_tip) = if playing == Some(true) {
            (self.pause, "Pause")
        } else {
            (self.play, "Play")
        };
        [
            button(BUTTON_BACK, self.back, "Back 30 seconds"),
            button(BUTTON_PLAY, play_icon, play_tip),
            button(BUTTON_FORWARD, self.forward, "Forward 30 seconds"),
        ]
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        for icon in [self.back, self.play, self.pause, self.forward] {
            // SAFETY: created by CreateIconIndirect and owned here.
            let _ = unsafe { DestroyIcon(icon) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_cover_their_middle_and_leave_the_corners_clear() {
        for glyph in [Glyph::Back, Glyph::Play, Glyph::Forward] {
            let alpha = rasterize(glyph, 16);
            assert_eq!(alpha[0], 0);
            assert!(alpha[8 * 16 + 8] > 0 || alpha[8 * 16 + 7] > 0);
        }
        let pause = rasterize(Glyph::Pause, 16);
        assert_eq!(pause[8 * 16 + 8], 0, "the gap between the bars");
        assert_eq!(pause[8 * 16 + 5], 255);
    }
}
