//! Cover images decoded at the size they are drawn, and freed once off screen.
//!
//! GPUI's default loader keeps every image it has ever drawn, at full size, in
//! memory and in each window's GPU atlas until the app quits. Covers come in
//! at 500 px but are mostly drawn at 48–88 pt, so this cache decodes each
//! cover at its drawn pixel size once it is on screen or close to it, and drops
//! it a little while after it no longer is.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{
    AnyWindowHandle, App, Bounds, Global, ImageCacheError, Pixels, RenderImage, Window, WindowId,
};

/// How long a cover stays after it was last on or near the screen, so going
/// back and forth between pages does not decode it again.
const KEEP: Duration = Duration::from_secs(20);
/// How many covers a window keeps once they are off screen, the latest ones, so
/// scrolling through a whole library doesn't gather all of it.
const SPARE: usize = 48;
/// Longer than laying out a frame takes: a cover last used this long before the
/// window's latest one isn't in the frame it shows.
const FRAME: Duration = Duration::from_millis(250);
/// How often unused covers are looked for.
const SWEEP_EVERY: Duration = Duration::from_secs(5);

type Loaded = Result<Arc<RenderImage>, ImageCacheError>;

struct Entry {
    image: Option<Loaded>,
    used: Instant,
    decoded: Option<Instant>,
}

struct WindowCovers {
    handle: AnyWindowHandle,
    entries: HashMap<(PathBuf, u32), Entry>,
    /// When this window last had a cover on or near the screen.
    drawn: Instant,
}

#[derive(Default)]
struct CoverCache {
    windows: HashMap<WindowId, WindowCovers>,
    sweeping: bool,
    /// Covers over [`SPARE`] are about to be dropped.
    trimming: bool,
    /// Covers were dropped since freed memory was last handed back.
    freed: bool,
}

impl Global for CoverCache {}

/// Start the fade when pixels are available. Reusing a warm entry never
/// restarts its animation.
pub(super) fn opacity(path: &Path, pixels: u32, window: &Window, cx: &App) -> f32 {
    let decoded = cx
        .try_global::<CoverCache>()
        .and_then(|cache| cache.windows.get(&window.window_handle().window_id()))
        .and_then(|covers| covers.entries.get(&(path.to_path_buf(), pixels)))
        .and_then(|entry| entry.decoded);
    let Some(start) = decoded else { return 1. };
    let t = start.elapsed().as_secs_f32() / 0.18;
    if t >= 1. {
        return 1.;
    }
    window.request_animation_frame();
    1. - (1. - t).powi(3)
}

/// The cover at `path`, decoded to fit `pixels` square (0 keeps its own size).
/// `None` until [`keep`] has loaded it.
pub(super) fn get(path: &Path, pixels: u32, window: &Window, cx: &App) -> Option<Loaded> {
    cx.try_global::<CoverCache>()?
        .windows
        .get(&window.window_handle().window_id())?
        .entries
        .get(&(path.to_path_buf(), pixels))?
        .image
        .clone()
}

/// How many covers are held in memory, over all windows.
pub fn covers_in_memory(cx: &App) -> usize {
    cx.try_global::<CoverCache>().map_or(0, |cache| {
        let windows = cache.windows.values();
        windows.map(|covers| covers.entries.len()).sum()
    })
}

/// Loads the cover drawn at `bounds`, or keeps it loaded, if it is on screen or
/// within half a window of it. The window redraws once it is ready.
///
/// A page lays out all its covers, however long it is, so loading each one drawn
/// would hold a whole library in memory.
pub(super) fn keep(
    path: &Path,
    pixels: u32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let near = window.viewport_size().height / 2.;
    if !bounds.intersects(&window.content_mask().bounds.dilate(near)) {
        return;
    }
    let handle = window.window_handle();
    let id = handle.window_id();
    let now = Instant::now();
    let key = (path.to_path_buf(), pixels);
    let cache = cx.default_global::<CoverCache>();
    let covers = cache.windows.entry(id).or_insert_with(|| WindowCovers {
        handle,
        entries: HashMap::new(),
        drawn: now,
    });
    covers.drawn = now;
    if let Some(entry) = covers.entries.get_mut(&key) {
        entry.used = now;
        return;
    }
    covers.entries.insert(
        key.clone(),
        Entry {
            image: None,
            used: now,
            decoded: None,
        },
    );
    let start_sweep = !std::mem::replace(&mut cache.sweeping, true);
    // Once this frame is laid out, so covers it shows are known.
    if !std::mem::replace(&mut cache.trimming, true) {
        cx.defer(|cx| {
            cx.default_global::<CoverCache>().trimming = false;
            drop_unused(cx);
        });
    }

    let decode = cx
        .background_executor()
        .spawn(async move { decode(&key.0, key.1).map(Arc::new) });
    let path = path.to_path_buf();
    cx.spawn(async move |cx| {
        let image = decode
            .await
            .map_err(|error| ImageCacheError::Other(Arc::new(error)));
        cx.update(|cx| {
            let cache = cx.default_global::<CoverCache>();
            if let Some(entry) = cache
                .windows
                .get_mut(&id)
                .and_then(|covers| covers.entries.get_mut(&(path, pixels)))
            {
                entry.decoded = image.is_ok().then(Instant::now);
                entry.image = Some(image);
            }
            let _ = handle.update(cx, |_, window, _| window.refresh());
        });
    })
    .detach();

    if start_sweep {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(SWEEP_EVERY).await;
                if !cx.update(sweep) {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Drops unused covers and hands their memory back. Returns whether there is
/// anything left to watch.
fn sweep(cx: &mut App) -> bool {
    let open = cx.windows();
    let cache = cx.default_global::<CoverCache>();
    // A closed window's atlas is gone with it; its decoded images go here.
    let windows = cache.windows.len();
    cache
        .windows
        .retain(|_, covers| open.contains(&covers.handle));
    cache.freed |= cache.windows.len() < windows;
    let done = cache.windows.is_empty();
    if done {
        cache.sweeping = false;
    }
    drop_unused(cx);
    if std::mem::take(&mut cx.default_global::<CoverCache>().freed) {
        release_free_memory();
    }
    !done
}

/// Drops covers that have been off screen for a while, and the longest unused of
/// the others over [`SPARE`].
fn drop_unused(cx: &mut App) {
    let now = Instant::now();
    let cache = cx.default_global::<CoverCache>();

    let mut drops = Vec::new();
    for covers in cache.windows.values_mut() {
        // Never drop what the window's latest frame showed; that frame may be
        // shown again without a new layout.
        let drawn = covers.drawn;
        let unused = |entry: &Entry| entry.image.is_some() && entry.used + FRAME < drawn;
        let mut spare: Vec<Instant> = covers
            .entries
            .values()
            .filter(|entry| unused(entry))
            .map(|entry| entry.used)
            .collect();
        spare.sort_unstable_by(|a, b| b.cmp(a));
        let oldest = spare.get(SPARE).copied();
        let mut images = Vec::new();
        covers.entries.retain(|_, entry| {
            let stale = unused(entry)
                && (now.duration_since(entry.used) > KEEP
                    || oldest.is_some_and(|oldest| entry.used <= oldest));
            if stale && let Some(Ok(image)) = entry.image.take() {
                images.push(image);
            }
            !stale
        });
        if !images.is_empty() {
            drops.push((covers.handle, images));
        }
    }
    cache.freed |= !drops.is_empty();
    for (handle, images) in drops {
        let _ = handle.update(cx, |_, window, _| {
            for image in images {
                let _ = window.drop_image(image);
            }
        });
    }
}

fn decode(path: &Path, pixels: u32) -> anyhow::Result<RenderImage> {
    let image = image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()?;
    let image = if pixels > 0 && pixels < image.width().max(image.height()) {
        image.resize(pixels, pixels, image::imageops::FilterType::CatmullRom)
    } else {
        image
    };
    let mut data = image.into_rgba8();
    // GPUI draws BGRA.
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(RenderImage::new(vec![image::Frame::new(data)]))
}

/// Hands memory freed by dropped covers back to macOS now, rather than when
/// the system next asks for it.
fn release_free_memory() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        // SAFETY: a null zone means all zones; a goal of 0 releases what it can.
        unsafe {
            malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
        }
    }
}
