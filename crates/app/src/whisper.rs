//! Downloadable, local Whisper transcription for machines without Apple SpeechAnalyzer.
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CODEC_TYPE_NULL, DecoderOptions},
    errors::Error,
    formats::{FormatOptions, SeekMode, SeekTo, Track},
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
    units::Time,
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::transcript::Line;

/// Pinned `ggerganov/whisper.cpp` commit on Hugging Face so model downloads
/// never break if the floating `main` branch moves.
const HF_REVISION: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";
/// Ranged download piece size (8 MiB): bounds per-request stall time and lets
/// interrupted downloads resume cleanly from the `.part` file.
const DOWNLOAD_PIECE: u64 = 8 << 20;
const DOWNLOAD_ATTEMPTS: u32 = 3;

/// The multilingual whisper.cpp models read along can download. Both stay on
/// disk once downloaded, so switching between them is instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Model {
    /// large-v3-turbo, five-bit: near large-v3 accuracy, and much better than
    /// the small models with accents and names.
    Turbo,
    /// small, eight-bit: less than half the download and RAM, and ~7x faster
    /// on CPU-only / low-spec laptops.
    Small,
}

impl Default for Model {
    fn default() -> Self {
        // Apple Silicon runs Turbo on Metal; CPU-bound Windows/Linux PCs
        // should default to Small so read along stays comfortably ahead of
        // playback even on low-spec laptops.
        if cfg!(target_os = "macos") {
            Self::Turbo
        } else {
            Self::Small
        }
    }
}

impl Model {
    pub const ALL: [Self; 2] = [Self::Turbo, Self::Small];

    /// Models in display order: recommended option first for this platform.
    pub fn choices() -> [Self; 2] {
        if cfg!(target_os = "macos") {
            [Self::Turbo, Self::Small]
        } else {
            [Self::Small, Self::Turbo]
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Turbo => "Most accurate",
            Self::Small => "Fast",
        }
    }

    /// Names the model in transcript cache paths, so one model's
    /// transcripts never stand in for another's.
    pub fn id(self) -> &'static str {
        match self {
            Self::Turbo => "large-v3-turbo-q5_0",
            Self::Small => "small-q8_0",
        }
    }

    fn file(self) -> String {
        format!("ggml-{}.bin", self.id())
    }

    fn url(self) -> String {
        format!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/{HF_REVISION}/{}",
            self.file()
        )
    }

    /// Verified Hugging Face LFS object size in bytes.
    fn size(self) -> u64 {
        match self {
            Self::Turbo => 574_041_195,
            Self::Small => 264_464_607,
        }
    }

    /// SHA-256 of the model payload, not its LFS pointer.
    fn sha256(self) -> &'static str {
        match self {
            Self::Turbo => "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
            Self::Small => "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
        }
    }

    /// Rounded-up decimal megabytes for download labels.
    pub fn megabytes(self) -> u64 {
        self.size().div_ceil(1_000_000)
    }
}

const DEFAULT_MODEL_INDEX: u8 = if cfg!(target_os = "macos") { 0 } else { 1 };

/// The model in use, from Settings.
static SELECTED: AtomicU8 = AtomicU8::new(DEFAULT_MODEL_INDEX);

pub fn selected() -> Model {
    Model::ALL
        .get(SELECTED.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or_default()
}

/// Uses `model` from now on. Other downloaded models stay, so switching back
/// needs no download; only the base model earlier versions downloaded is
/// deleted, on its own thread since this is called from the main thread.
pub fn select(model: Model) {
    let index = Model::ALL.iter().position(|m| *m == model).unwrap_or(0);
    SELECTED.store(index as u8, Ordering::Relaxed);
    std::thread::spawn(|| {
        let Ok(_guard) = MODEL_IO.lock() else {
            return;
        };
        if let Ok(directory) = models_directory() {
            let _ = std::fs::remove_file(directory.join("ggml-base-q8_0.bin"));
            let _ = std::fs::remove_file(directory.join("ggml-base-q8_0.bin.part"));
        }
    });
}

/// Whether `model` is downloaded and complete.
pub fn installed(model: Model) -> bool {
    model_path(model).is_ok_and(|path| path.metadata().is_ok_and(|m| m.len() == model.size()))
}

struct LoadedModel {
    model: Model,
    using_gpu: bool,
    // Dropped before `context` (fields drop in declaration order).
    state: whisper_rs::WhisperState,
    context: WhisperContext,
}

static CONTEXT: Mutex<Option<LoadedModel>> = Mutex::new(None);
pub(crate) static MODEL_IO: Mutex<()> = Mutex::new(());
static LOGGING: std::sync::Once = std::sync::Once::new();
static FOREGROUND_REQUESTS: AtomicUsize = AtomicUsize::new(0);
/// Set when the app quits: every transcription stops, even mid-window.
pub(crate) static QUITTING: AtomicBool = AtomicBool::new(false);
/// Set when GPU acceleration is unavailable, explicitly disabled, or failed so
/// Whisper runs on the AVX2/NEON CPU backend instead.
static GPU_DISABLED: AtomicBool = AtomicBool::new(false);
/// Set once a GPU inference succeeds in this launch, avoiding repeated crash
/// marker disk writes on subsequent windows.
#[cfg(not(target_os = "macos"))]
static GPU_VERIFIED: AtomicBool = AtomicBool::new(false);

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
unsafe extern "C" {
    fn unabridged_disable_vulkan();
    fn unabridged_vulkan_available() -> std::ffi::c_int;
}

fn cpu_forced_by_env() -> bool {
    std::env::var("UNABRIDGED_WHISPER_CPU")
        .ok()
        .is_some_and(|value| {
            let trimmed = value.trim();
            !trimmed.is_empty() && trimmed != "0" && !trimmed.eq_ignore_ascii_case("false")
        })
}

fn gpu_disabled() -> bool {
    GPU_DISABLED.load(Ordering::Relaxed) || cpu_forced_by_env()
}

#[cfg(not(target_os = "macos"))]
fn gpu_crash_marker() -> Option<PathBuf> {
    crate::paths::support()
        .ok()
        .map(|dir| dir.join("whisper-gpu.pending"))
}

/// Write-ahead marker around GPU driver calls on Vulkan platforms: if the
/// driver crashes the process natively, the next launch sees the leftover
/// marker; twice in a row keeps this version on CPU until the app updates.
#[cfg(not(target_os = "macos"))]
struct GpuCrashGuard {
    path: Option<PathBuf>,
}

#[cfg(not(target_os = "macos"))]
impl GpuCrashGuard {
    fn arm() -> Self {
        let Some(path) = gpu_crash_marker() else {
            return Self { path: None };
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(&path, env!("CARGO_PKG_VERSION")).is_ok() {
            Self { path: Some(path) }
        } else {
            Self { path: None }
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl Drop for GpuCrashGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Prepares Whisper's native GPU/CPU environment at startup before GPUI opens
/// any windows.
///
/// - Checks `UNABRIDGED_WHISPER_CPU` and any leftover GPU crash marker from a
///   previous run of this build.
/// - On Windows x86_64, activates the `vulkan-1.dll` delay-load probe/stub so
///   machines without Vulkan 1.2+ never hit a missing-DLL dialog and cleanly
///   fall back to AVX2 CPU.
/// - On Linux, initializes `ggml-vulkan` up front before GPUI creates its
///   window so the two Vulkan instances are never initialized concurrently.
pub fn prepare_environment() {
    if cpu_forced_by_env() {
        GPU_DISABLED.store(true, Ordering::Relaxed);
    }

    // A leftover marker means a GPU call never returned: a driver crash, or
    // just the app being killed mid-transcription. One is set aside as a
    // suspect and the GPU tried again; a second in a row with the suspect
    // still there (no GPU success in between) keeps this version on CPU.
    #[cfg(not(target_os = "macos"))]
    if let Some(marker) = gpu_crash_marker() {
        let suspect = marker.with_extension("suspect");
        let this_version = |path: &Path| {
            std::fs::read_to_string(path)
                .is_ok_and(|version| version.trim() == env!("CARGO_PKG_VERSION"))
        };
        if this_version(&marker) {
            if this_version(&suspect) {
                GPU_DISABLED.store(true, Ordering::Relaxed);
            } else {
                let _ = std::fs::rename(&marker, &suspect);
            }
        } else {
            let _ = std::fs::remove_file(&marker);
            if !this_version(&suspect) {
                let _ = std::fs::remove_file(&suspect);
            }
        }
    }

    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        if GPU_DISABLED.load(Ordering::Relaxed) {
            // SAFETY: thread-safe atomic store inside `vulkan_delayload.c`,
            // called at startup before any Whisper backend initializes.
            unsafe { unabridged_disable_vulkan() };
        } else if unsafe { unabridged_vulkan_available() } == 0 {
            GPU_DISABLED.store(true, Ordering::Relaxed);
        }
    }

    #[cfg(target_os = "linux")]
    if !GPU_DISABLED.load(Ordering::Relaxed) {
        let _guard = GpuCrashGuard::arm();
        let devices = whisper_rs::vulkan::list_devices();
        if devices.is_empty() {
            GPU_DISABLED.store(true, Ordering::Relaxed);
        }
    }
}

/// Whisper's abort callback: stop when the app is quitting, when nobody wants
/// this transcription any more, or when foreground work interrupts prefetch.
unsafe extern "C" fn should_abort(user_data: *mut std::ffi::c_void) -> bool {
    if QUITTING.load(Ordering::Relaxed) {
        return true;
    }
    if user_data.is_null() {
        return false;
    }
    // SAFETY: `user_data` points to the stack-local `Request` inside
    // `transcribe_with_request`, which stays live for the entire `state.full` call.
    let request = unsafe { &*(user_data as *const Request<'_>) };
    request.should_stop()
}

pub(crate) struct Request<'a> {
    foreground: &'a AtomicUsize,
    prefetch: bool,
    /// Nobody wants the result any more (read along moved on): stop at the
    /// next window so a newer request gets the engine.
    stop: &'a dyn Fn() -> bool,
}

impl<'a> Request<'a> {
    pub(crate) fn new(
        foreground: &'a AtomicUsize,
        prefetch: bool,
        stop: &'a dyn Fn() -> bool,
    ) -> Self {
        if !prefetch {
            foreground.fetch_add(1, Ordering::SeqCst);
        }
        Self {
            foreground,
            prefetch,
            stop,
        }
    }

    fn should_stop(&self) -> bool {
        (self.stop)()
            || QUITTING.load(Ordering::Relaxed)
            || (self.prefetch && self.foreground.load(Ordering::SeqCst) > 0)
    }

    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            !(self.stop)() && !QUITTING.load(Ordering::Relaxed),
            "Transcription stopped"
        );
        ensure!(
            !self.prefetch || self.foreground.load(Ordering::SeqCst) == 0,
            "Speech prefetch interrupted by foreground transcription"
        );
        Ok(())
    }

    pub(crate) fn lock<'b, T>(&self, context: &'b Mutex<T>) -> Result<MutexGuard<'b, T>> {
        self.check()?;
        let guard = if self.prefetch {
            context
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Speech engine busy"))?
        } else {
            context
                .lock()
                .map_err(|_| anyhow::anyhow!("Speech engine lock failed"))?
        };
        self.check()?;
        Ok(guard)
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        if !self.prefetch {
            self.foreground.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Whether the optional local model is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// No complete model is installed.
    NotDownloaded,
    /// A complete model is available locally.
    Ready,
}

pub(crate) fn models_directory() -> Result<PathBuf> {
    Ok(crate::paths::support()?.join("Models"))
}

fn model_path(model: Model) -> Result<PathBuf> {
    Ok(models_directory()?.join(model.file()))
}

/// Inspect the downloaded model without loading it into memory.
pub fn status() -> Result<Status> {
    models_directory()?;
    Ok(if installed(selected()) {
        Status::Ready
    } else {
        Status::NotDownloaded
    })
}

/// Download and verify the model, resuming from any partial file in 8 MiB
/// ranged pieces and reporting progress from zero to one.
pub fn download(mut progress: impl FnMut(f32)) -> Result<()> {
    let _guard = MODEL_IO
        .lock()
        .map_err(|_| anyhow::anyhow!("Model download lock failed"))?;
    if status()? == Status::Ready {
        progress(1.);
        return Ok(());
    }
    let model = selected();
    let path = model_path(model)?;
    std::fs::create_dir_all(path.parent().context("No models directory")?)?;
    let part = path.with_extension("bin.part");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(download_and_verify(
            &model.url(),
            model.size(),
            model.sha256(),
            &part,
            &path,
            &mut progress,
        ))
}

pub(crate) async fn download_and_verify(
    url: &str,
    expected_size: u64,
    expected_sha256: &str,
    part: &Path,
    path: &Path,
    progress: &mut impl FnMut(f32),
) -> Result<()> {
    // A stalled connection fails instead of waiting forever; ranged 8 MiB
    // pieces let interrupted downloads resume instead of restarting from zero.
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .build()?;
    download_to_part(&client, url, expected_size, part, progress).await?;

    let actual_size = std::fs::metadata(part)?.len();
    if actual_size != expected_size {
        let _ = std::fs::remove_file(part);
        bail!("Incomplete speech model download");
    }
    if verify_sha256(part, expected_sha256).is_err() {
        let _ = std::fs::remove_file(part);
        bail!("Speech model checksum mismatch");
    }
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(part, path)?;
    progress(1.);
    Ok(())
}

async fn download_to_part(
    client: &reqwest::Client,
    url: &str,
    expected_size: u64,
    part: &Path,
    progress: &mut impl FnMut(f32),
) -> Result<()> {
    // Hugging Face redirects to a signed CDN URL; reuse it across pieces and
    // fall back to the pinned URL if the link expires or a piece errors.
    let mut location = url.to_owned();
    let mut failures = 0u32;
    loop {
        ensure!(!QUITTING.load(Ordering::Relaxed), "Download canceled");
        let mut have = std::fs::metadata(part).map_or(0, |meta| meta.len());
        if have > expected_size {
            let _ = std::fs::remove_file(part);
            have = 0;
        }
        progress((have as f32 / expected_size as f32).clamp(0., 1.));
        if have == expected_size {
            return Ok(());
        }
        let end = (have + DOWNLOAD_PIECE).min(expected_size) - 1;
        match download_piece(client, &location, part, have, end, expected_size, progress).await {
            Ok(final_url) => {
                location = final_url;
                failures = 0;
            }
            Err(error) if QUITTING.load(Ordering::Relaxed) => return Err(error),
            Err(error) => {
                failures += 1;
                if failures >= DOWNLOAD_ATTEMPTS {
                    return Err(error);
                }
                location = url.to_owned();
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

fn parse_content_range_start(value: &str) -> Option<u64> {
    value
        .strip_prefix("bytes ")?
        .split_once('-')?
        .0
        .parse()
        .ok()
}

async fn download_piece(
    client: &reqwest::Client,
    url: &str,
    part: &Path,
    have: u64,
    end: u64,
    expected_size: u64,
    progress: &mut impl FnMut(f32),
) -> Result<String> {
    let mut response = client
        .get(url)
        .header(reqwest::header::RANGE, format!("bytes={have}-{end}"))
        .send()
        .await?
        .error_for_status()?;
    let final_url = response.url().to_string();
    let status = response.status();
    let (mut file, mut written) = match status {
        reqwest::StatusCode::PARTIAL_CONTENT => {
            let range_start = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_content_range_start);
            ensure!(
                range_start == Some(have),
                "Speech model server sent an unexpected byte range"
            );
            let file = OpenOptions::new().append(true).create(true).open(part)?;
            (file, have)
        }
        reqwest::StatusCode::OK => {
            let file = OpenOptions::new()
                .write(true)
                .truncate(true)
                .create(true)
                .open(part)?;
            (file, 0)
        }
        other => bail!("Unexpected HTTP status {other} while downloading speech model"),
    };
    let mut piece_bytes = 0u64;
    while let Some(chunk) = response.chunk().await? {
        ensure!(!QUITTING.load(Ordering::Relaxed), "Download canceled");
        let next = written
            .checked_add(chunk.len() as u64)
            .context("Speech model size overflow")?;
        ensure!(next <= expected_size, "Speech model exceeds expected size");
        file.write_all(&chunk)?;
        written = next;
        piece_bytes += chunk.len() as u64;
        progress((written as f32 / expected_size as f32).clamp(0., 1.));
    }
    file.sync_all()?;
    ensure!(
        piece_bytes > 0 || written == expected_size,
        "Speech model server returned an empty piece"
    );
    Ok(final_url)
}

fn verify_sha256(path: &Path, expected_sha256: &str) -> Result<()> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    ensure!(
        hex::encode(hash.finalize()) == expected_sha256,
        "Speech model checksum mismatch"
    );
    Ok(())
}

/// Remove every downloaded model and release the in-memory context.
pub fn remove() -> Result<()> {
    let _guard = MODEL_IO
        .lock()
        .map_err(|_| anyhow::anyhow!("Model download lock failed"))?;
    let mut context = CONTEXT
        .lock()
        .map_err(|_| anyhow::anyhow!("Speech engine lock failed"))?;
    *context = None;
    for model in Model::ALL {
        let path = model_path(model)?;
        let _ = std::fs::remove_file(path.with_extension("bin.part"));
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// Convert a BCP-47 locale to a language supported by Whisper.
/// Languages the base model transcribes well enough to read along with.
/// Others come out wrong, often in another script (Malayalam came out as
/// Tamil and Urdu script), so read along says it isn't available instead.
const SUPPORTED: &[&str] = &[
    "en", "es", "fr", "de", "it", "pt", "nl", "ru", "pl", "uk", "ca", "sv", "ja", "zh", "ko", "tr",
];

pub fn language(locale: &str) -> Result<String> {
    let mut code = locale
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if code == "yue" {
        code = "zh".into();
    }
    // SUPPORTED only lists languages whisper itself ships, so the answer is
    // static — asking the C++ library would just be a chance for it to crash.
    ensure!(
        SUPPORTED.contains(&code.as_str()),
        "Read along isn’t available for this book’s language on this computer yet."
    );
    Ok(code)
}

/// Polyphase windowed-sinc 16 kHz resampler whose filter bank is built once per
/// chapter instead of recomputing trig weights for every 10 s / 30 s window.
struct Resampler {
    rate: u32,
    table: Vec<f32>,
}

impl Resampler {
    const PHASES: usize = 256;
    const RADIUS: isize = 8;
    const TAPS: usize = (Self::RADIUS * 2) as usize;

    fn new(rate: u32) -> Self {
        if rate == 16_000 {
            return Self {
                rate,
                table: Vec::new(),
            };
        }
        let cutoff = (16_000. / f64::from(rate)).min(1.) * 0.92;
        let mut table = vec![0f32; Self::PHASES * Self::TAPS];
        for phase in 0..Self::PHASES {
            let frac = phase as f64 / Self::PHASES as f64;
            let row = &mut table[phase * Self::TAPS..(phase + 1) * Self::TAPS];
            let mut weight = 0.;
            for (tap, slot) in row.iter_mut().enumerate() {
                let distance = frac - (tap as isize - Self::RADIUS + 1) as f64;
                let x = std::f64::consts::PI * distance * cutoff;
                let sinc = if x.abs() < 1e-10 { 1. } else { x.sin() / x };
                let window =
                    0.5 + 0.5 * (std::f64::consts::PI * distance / Self::RADIUS as f64).cos();
                let w = sinc * window;
                *slot = w as f32;
                weight += w;
            }
            let inv = (1. / weight) as f32;
            for w in row {
                *w *= inv;
            }
        }
        Self { rate, table }
    }

    fn process(&self, input: &[f32]) -> Vec<f32> {
        if self.rate == 16_000 || input.is_empty() {
            return input.to_vec();
        }
        let count = (input.len() as u64 * 16_000 / u64::from(self.rate)) as usize;
        if count == 0 {
            return Vec::new();
        }
        let step = f64::from(self.rate) / 16_000.;
        let len = input.len();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let position = i as f64 * step;
            let center = position.floor() as isize;
            let frac = position - center as f64;
            let phase = ((frac * Self::PHASES as f64) as usize).min(Self::PHASES - 1);
            let row = &self.table[phase * Self::TAPS..(phase + 1) * Self::TAPS];
            let start = center - Self::RADIUS + 1;
            if start >= 0 && (start as usize + Self::TAPS) <= len {
                let slice = &input[start as usize..start as usize + Self::TAPS];
                let mut sum = 0f32;
                for (s, w) in slice.iter().zip(row) {
                    sum += *s * *w;
                }
                out.push(sum);
            } else {
                let mut sum = 0f32;
                let mut weight = 0f32;
                for (tap, &w) in row.iter().enumerate() {
                    let idx = start + tap as isize;
                    if idx >= 0 && (idx as usize) < len {
                        sum += input[idx as usize] * w;
                        weight += w;
                    }
                }
                out.push(if weight != 0. { sum / weight } else { 0. });
            }
        }
        out
    }
}

#[cfg(test)]
fn resample(input: &[f32], rate: u32) -> Vec<f32> {
    Resampler::new(rate).process(input)
}

fn thread_count(using_gpu: bool) -> i32 {
    // Inference on CPU is memory-bandwidth-bound: hyperthread siblings sharing
    // a core's execution units and memory bus cost more than they add, and
    // above 8 threads sync overhead outweighs gains on Whisper's matrices.
    // On GPU (Metal / Vulkan), the CPU only runs mel spectrogram + light glue,
    // so 4 physical threads avoid waking efficiency cores unnecessarily.
    let cap = if using_gpu { 4 } else { 8 };
    std::env::var("WHISPER_THREADS")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| num_cpus::get_physical().clamp(1, cap) as i32)
}

fn load_model_with_backend(model: Model, use_gpu: bool) -> Result<LoadedModel> {
    // `UNABRIDGED_WHISPER_LOG=1` leaves whisper.cpp's own log on stderr
    // (backend, device, buffers) for diagnosing slow machines.
    if std::env::var_os("UNABRIDGED_WHISPER_LOG").is_none() {
        LOGGING.call_once(whisper_rs::install_logging_hooks);
    }
    let path = model_path(model)?;
    let path_str = path.to_str().context("Invalid model path")?;
    #[cfg(not(target_os = "macos"))]
    let guard = use_gpu.then(GpuCrashGuard::arm);
    let mut ctx_params = WhisperContextParameters::default();
    ctx_params.use_gpu(use_gpu);
    // Flash attention speeds up Metal and the CPU, but halves Vulkan's speed
    // (measured on a Radeon RX 5500M: Turbo took 50 s for 70 s of audio
    // with it, 26 s without).
    ctx_params.flash_attn(!use_gpu || cfg!(target_os = "macos"));
    let result = WhisperContext::new_with_params(path_str, ctx_params)
        .and_then(|loaded| loaded.create_state().map(|state| (loaded, state)));
    match result {
        Ok((context, state)) => Ok(LoadedModel {
            model,
            using_gpu: use_gpu,
            state,
            context,
        }),
        Err(error) => {
            // A GPU error only moves this launch to the CPU.
            #[cfg(not(target_os = "macos"))]
            drop(guard);
            Err(error.into())
        }
    }
}

fn load_model(model: Model) -> Result<LoadedModel> {
    let want_gpu = !gpu_disabled();
    match load_model_with_backend(model, want_gpu) {
        Ok(loaded) => Ok(loaded),
        Err(_) if want_gpu => {
            GPU_DISABLED.store(true, Ordering::Relaxed);
            load_model_with_backend(model, false)
        }
        Err(error) => Err(error),
    }
}

fn absolute_line(offset: f64, start: i64, end: i64, limit: f64, text: String) -> Line {
    Line {
        start: (offset + start as f64 * 0.01).min(limit),
        end: (offset + end as f64 * 0.01).min(limit),
        text,
        words: Vec::new(),
    }
}

pub(crate) fn audio_track(tracks: &[Track]) -> Result<&Track> {
    tracks
        .iter()
        .find(|track| {
            track.codec_params.codec != CODEC_TYPE_NULL
                && track.codec_params.sample_rate.is_some_and(|rate| rate > 0)
        })
        .context("No audio track")
}

/// Decode and transcribe a range, streaming absolute-time segments after each window.
#[allow(clippy::too_many_arguments)]
pub fn transcribe(
    model: Model,
    path: &Path,
    from: f64,
    to: f64,
    locale: &str,
    prompt: Option<&str>,
    stop: &dyn Fn() -> bool,
    on_line: impl FnMut(Line),
) -> Result<Vec<Line>> {
    let request = Request::new(&FOREGROUND_REQUESTS, false, stop);
    transcribe_with_request(model, path, from, to, locale, prompt, on_line, &request)
}

/// Prefetch only while the engine is idle, yielding between windows to live read along.
#[allow(clippy::too_many_arguments)]
pub fn prefetch(
    model: Model,
    path: &Path,
    from: f64,
    to: f64,
    locale: &str,
    prompt: Option<&str>,
    stop: &dyn Fn() -> bool,
    on_line: impl FnMut(Line),
) -> Result<Vec<Line>> {
    let request = Request::new(&FOREGROUND_REQUESTS, true, stop);
    transcribe_with_request(model, path, from, to, locale, prompt, on_line, &request)
}

#[allow(clippy::too_many_arguments)]
fn transcribe_with_request(
    model: Model,
    path: &Path,
    from: f64,
    to: f64,
    locale: &str,
    prompt: Option<&str>,
    mut on_line: impl FnMut(Line),
    request: &Request<'_>,
) -> Result<Vec<Line>> {
    request.check()?;
    ensure!(
        from.is_finite() && to.is_finite() && from >= 0. && to > from,
        "Invalid transcription range"
    );
    let language = language(locale)?;
    let audio = OpenAudio::open(path, from)?;
    let mut context = request.lock(&CONTEXT)?;
    let want_gpu = !gpu_disabled();
    if context
        .as_ref()
        .is_none_or(|loaded| loaded.model != model || (loaded.using_gpu && !want_gpu))
    {
        // Free the old model before loading the new one.
        *context = None;
        *context = Some(load_model(model)?);
    }
    // Pre-tokenize the rare-only book glossary once per chapter (max 64 tokens).
    // Uses `set_tokens` rather than `set_initial_prompt` to avoid a per-window
    // CString leak in whisper-rs 0.16. Pass `p.len().max(64)` as max_tokens so
    // whisper.cpp's byte-level BPE (at most 1 token/byte) never returns a
    // negative length (which whisper-rs 0.16 only guards against `-1`).
    let prompt_tokens: Vec<i32> = prompt
        .filter(|p| !p.trim().is_empty())
        .and_then(|p| {
            let cap = p.len().max(64);
            context
                .as_ref()?
                .context
                .tokenize(p, cap)
                .ok()
                .map(|mut t| {
                    t.truncate(64);
                    t
                })
        })
        .unwrap_or_default();
    let mut lines = Vec::new();
    let infer = |resampled: &[f32], offset: f64| -> Result<()> {
        request.check()?;
        if resampled.is_empty() || is_silent_window(resampled) {
            return Ok(());
        }
        let build_params = |threads: i32| {
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_language(Some(&language));
            params.set_n_threads(threads);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            params.set_no_context(true);
            if !prompt_tokens.is_empty() {
                params.set_tokens(&prompt_tokens);
            }
            // Disable Whisper's multi-pass temperature fallback loop (default 0.2
            // retries the entire decoder up to 5x on pauses or chapter intros).
            params.set_temperature_inc(0.0);
            // Quitting, switching chapters, or foreground preemption shouldn't
            // wait for the rest of a 30-second window. The raw callback, not
            // whisper-rs's `set_abort_callback_safe`: that one reads its boxed
            // closure back as the wrong type and crashes.
            // SAFETY: `should_abort` only reads `QUITTING` and `request`, which
            // stays live for the duration of `state.full`.
            unsafe {
                params.set_abort_callback(Some(should_abort));
                params.set_abort_callback_user_data(
                    (request as *const Request<'_>).cast_mut().cast(),
                );
            }
            params
        };

        let loaded = context.as_mut().context("Speech engine unavailable")?;
        let using_gpu = loaded.using_gpu;
        let threads = thread_count(using_gpu);
        // Keep `context` alive while its state runs.
        let _ = &loaded.context;
        #[cfg(not(target_os = "macos"))]
        let guard = (using_gpu && !GPU_VERIFIED.load(Ordering::Relaxed)).then(GpuCrashGuard::arm);
        let run = loaded.state.full(build_params(threads), resampled);
        if let Err(error) = run {
            if using_gpu && !request.should_stop() {
                // A GPU error only moves this launch to the CPU.
                #[cfg(not(target_os = "macos"))]
                drop(guard);
                GPU_DISABLED.store(true, Ordering::Relaxed);
                *context = None;
                *context = Some(load_model_with_backend(model, false)?);
                let fallback = context.as_mut().context("Speech engine unavailable")?;
                let _ = &fallback.context;
                fallback
                    .state
                    .full(build_params(thread_count(false)), resampled)?;
            } else {
                return Err(error.into());
            }
        } else {
            #[cfg(not(target_os = "macos"))]
            if using_gpu
                && !GPU_VERIFIED.swap(true, Ordering::Relaxed)
                && let Some(marker) = gpu_crash_marker()
            {
                let _ = std::fs::remove_file(marker.with_extension("suspect"));
            }
        }
        request.check()?;
        let window_end = (offset + resampled.len() as f64 / 16_000.).min(to);
        let loaded = context.as_ref().context("Speech engine unavailable")?;
        for segment in loaded.state.as_iter() {
            let line = absolute_line(
                offset,
                segment.start_timestamp(),
                segment.end_timestamp(),
                window_end,
                segment.to_str_lossy()?.trim().to_string(),
            );
            if line.start < line.end && !line.text.is_empty() {
                on_line(line.clone());
                lines.push(line);
            }
        }
        Ok(())
    };
    audio.each_window(from, to, request, infer)?;
    Ok(lines)
}

/// A stretch of an audio file being decoded for a speech engine.
pub(crate) struct OpenAudio {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track_id: u32,
    time_base: symphonia::core::units::TimeBase,
    rate: u32,
}

impl OpenAudio {
    /// Opens the file at `from` seconds.
    pub(crate) fn open(path: &Path, from: f64) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|s| s.to_str()) {
            hint.with_extension(extension);
        }
        let mut format = symphonia::default::get_probe()
            .format(
                &hint,
                MediaSourceStream::new(Box::new(file), Default::default()),
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )?
            .format;
        let track = audio_track(format.tracks())?;
        let track_id = track.id;
        // HE-AAC files give the full (SBR) rate here, but Symphonia decodes
        // only the AAC core at half of it, so the decoded rate is what counts.
        let rate = track
            .codec_params
            .sample_rate
            .context("No audio sample rate")?;
        ensure!(rate > 0, "Invalid audio sample rate");
        let time_base = track.codec_params.time_base.context("No audio time base")?;
        let mut decoder = symphonia::default::get_codecs().make(
            &decoder_params(&track.codec_params),
            &DecoderOptions::default(),
        )?;
        format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: Time::from(from),
                track_id: Some(track_id),
            },
        )?;
        decoder.reset();
        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            rate,
        })
    }

    /// Hands `infer` the audio up to `to` as 16 kHz mono, a window at a time,
    /// each with where in the file it starts.
    pub(crate) fn each_window(
        self,
        from: f64,
        to: f64,
        request: &Request<'_>,
        mut infer: impl FnMut(&[f32], f64) -> Result<()>,
    ) -> Result<()> {
        let Self {
            mut format,
            mut decoder,
            track_id,
            time_base,
            mut rate,
        } = self;
        let mut rate_known = false;
        // Overlap Symphonia AAC/MP3 decoding + 16 kHz polyphase resampling with
        // inference so the engine never idles between windows. A 1-slot
        // bounded channel caps buffered PCM at ~2 MB.
        let cancel = AtomicBool::new(false);
        let is_prefetch = request.prefetch;
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(Vec<f32>, f64)>>(1);
        std::thread::scope(|scope| -> Result<()> {
            scope.spawn(|| {
                let mut samples = Vec::with_capacity(rate as usize * 31);
                let mut sample_buf: Option<(
                    u64,
                    symphonia::core::audio::SignalSpec,
                    SampleBuffer<f32>,
                )> = None;
                let mut resampler: Option<Resampler> = None;
                let mut offset = from;
                // For live read along, transcribe a short first stretch (10 s) so
                // the first sentences appear quickly even on low-spec CPUs, then
                // use 30 s windows for throughput on the rest of the chapter.
                let mut first_window = !is_prefetch;
                let mut produce = || -> Result<()> {
                    loop {
                        if cancel.load(Ordering::Relaxed) || QUITTING.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        let packet = match format.next_packet() {
                            Ok(packet) => packet,
                            Err(Error::IoError(error))
                                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                            {
                                break;
                            }
                            Err(error) => return Err(error.into()),
                        };
                        if packet.track_id() != track_id {
                            continue;
                        }
                        let time = time_base.calc_time(packet.ts());
                        let packet_start = time.seconds as f64 + time.frac;
                        if packet_start >= to {
                            break;
                        }
                        // A damaged packet costs a few milliseconds of audio, not the chapter.
                        let decoded = match decoder.decode(&packet) {
                            Ok(decoded) => decoded,
                            Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                            Err(error) => return Err(error.into()),
                        };
                        let spec = *decoded.spec();
                        let channels = spec.channels.count();
                        if !rate_known {
                            rate = spec.rate;
                            rate_known = true;
                            resampler = Some(Resampler::new(rate));
                        }
                        ensure!(
                            channels > 0 && rate > 0 && spec.rate == rate,
                            "Audio format changed during transcription"
                        );
                        let capacity = decoded.capacity() as u64;
                        let buffer = match sample_buf.as_mut() {
                            Some((cap, buf_spec, buf)) if *cap >= capacity && *buf_spec == spec => {
                                buf
                            }
                            _ => {
                                sample_buf = Some((
                                    capacity,
                                    spec,
                                    SampleBuffer::<f32>::new(capacity, spec),
                                ));
                                &mut sample_buf.as_mut().unwrap().2
                            }
                        };
                        buffer.copy_interleaved_ref(decoded);
                        let inv_rate = 1. / f64::from(rate);
                        match channels {
                            1 => {
                                for (index, &sample) in buffer.samples().iter().enumerate() {
                                    let time = packet_start + index as f64 * inv_rate;
                                    if time >= from && time < to {
                                        samples.push(sample);
                                    }
                                }
                            }
                            2 => {
                                for (index, frame) in
                                    buffer.samples().as_chunks::<2>().0.iter().enumerate()
                                {
                                    let time = packet_start + index as f64 * inv_rate;
                                    if time >= from && time < to {
                                        samples.push((frame[0] + frame[1]) * 0.5);
                                    }
                                }
                            }
                            _ => {
                                let inv_channels = 1. / channels as f32;
                                for (index, frame) in buffer.samples().chunks(channels).enumerate()
                                {
                                    let time = packet_start + index as f64 * inv_rate;
                                    if time >= from && time < to {
                                        samples.push(frame.iter().sum::<f32>() * inv_channels);
                                    }
                                }
                            }
                        }
                        let resampler_ref = resampler.get_or_insert_with(|| Resampler::new(rate));
                        loop {
                            let window_secs = if first_window { 10usize } else { 30usize };
                            let min_secs = if first_window { 7usize } else { 20usize };
                            let window = rate as usize * window_secs;
                            if samples.len() < window {
                                break;
                            }
                            let cut =
                                quietest_cut(&samples[..window], rate as usize * min_secs, rate);
                            let resampled = resampler_ref.process(&samples[..cut]);
                            samples.drain(..cut);
                            let chunk_offset = offset;
                            offset += cut as f64 / f64::from(rate);
                            first_window = false;
                            if tx.send(Ok((resampled, chunk_offset))).is_err() {
                                return Ok(());
                            }
                        }
                    }
                    if !samples.is_empty() && !cancel.load(Ordering::Relaxed) {
                        let resampled = resampler
                            .get_or_insert_with(|| Resampler::new(rate))
                            .process(&samples);
                        let _ = tx.send(Ok((resampled, offset)));
                    }
                    Ok(())
                };
                if let Err(error) = produce() {
                    let _ = tx.send(Err(error));
                }
                drop(tx);
            });
            let mut result = Ok(());
            for chunk in rx {
                match chunk.and_then(|(resampled, offset)| infer(&resampled, offset)) {
                    Ok(()) => {}
                    Err(error) => {
                        cancel.store(true, Ordering::Relaxed);
                        result = Err(error);
                        break;
                    }
                }
            }
            cancel.store(true, Ordering::Relaxed);
            result
        })
    }
}

/// Finds the quietest 200 ms pause between `min_cut` and `samples.len()` so
/// chunk boundaries fall between words instead of slicing mid-word at 30 s.
fn quietest_cut(samples: &[f32], min_cut: usize, rate: u32) -> usize {
    let len = samples.len();
    let frame = (rate as usize / 5).max(1); // 200 ms
    let step = (rate as usize / 10).max(1); // 100 ms
    if min_cut + frame >= len {
        return len;
    }
    let mut best_pos = len;
    let mut best_energy = f32::INFINITY;
    let mut pos = min_cut;
    while pos + frame <= len {
        let slice = &samples[pos..pos + frame];
        let energy = slice.iter().map(|s| s * s).sum::<f32>() / frame as f32;
        if energy < best_energy {
            best_energy = energy;
            best_pos = pos + frame / 2;
        }
        pos += step;
    }
    best_pos.clamp(min_cut, len)
}

/// Skips pure silence before calling Whisper so quiet gaps never produce
/// prompt hallucinations or waste CPU. Checks peak 200 ms frame RMS rather
/// than whole-window mean RMS so a brief spoken phrase (e.g. "Chapter One")
/// surrounded by silence is never dropped.
fn is_silent_window(samples: &[f32]) -> bool {
    if samples.is_empty() {
        return true;
    }
    const FRAME: usize = 3_200; // 200 ms at 16 kHz
    samples.chunks(FRAME).all(|chunk| {
        let mean_sq = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
        mean_sq.sqrt() < 0.0025
    })
}

/// Some Audible AAC-LC files set "depends on core coder" in their two-byte
/// AudioSpecificConfig without the delay that should follow. Apple's decoder
/// ignores it; Symphonia stops with "unexpected end of bitstream". The flag
/// means nothing for AAC-LC, so it's cleared.
pub(crate) fn decoder_params(
    params: &symphonia::core::codecs::CodecParameters,
) -> symphonia::core::codecs::CodecParameters {
    let mut params = params.clone();
    if let Some(config) = params.extra_data.as_mut()
        && config.len() == 2
        && config[0] >> 3 == 2
    {
        config[1] &= !0b111;
    }
    params
}

/// Frees the loaded model before the process exits. ggml's Metal backend
/// asserts at exit while a model is still loaded, which crashed the app on
/// quit after read along had run. Stops any transcription first and waits
/// up to three seconds for it to let go.
pub fn shutdown() {
    QUITTING.store(true, Ordering::Relaxed);
    // A running transcription stops at its next check (or Whisper's abort
    // callback) and lets go of the context; give it a moment.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if let Ok(mut context) = CONTEXT.try_lock() {
            context.take();
            return;
        }
        if std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_has_its_own_file_and_cache_name() {
        assert_eq!(Model::Turbo.file(), "ggml-large-v3-turbo-q5_0.bin");
        assert_eq!(Model::Small.file(), "ggml-small-q8_0.bin");
        assert_eq!(Model::Turbo.megabytes(), 575);
        assert_eq!(Model::Small.megabytes(), 265);
        assert_eq!(selected(), Model::default());
    }

    #[test]
    fn a_stopped_request_gives_up() {
        let foreground = AtomicUsize::new(0);
        let wanted = std::cell::Cell::new(true);
        let stop = || !wanted.get();
        let request = Request::new(&foreground, false, &stop);
        assert!(request.check().is_ok());
        wanted.set(false);
        assert!(request.check().is_err());
        assert!(request.lock(&Mutex::new(())).is_err());
    }

    /// The full native path end to end, no interface: download the model,
    /// decode audio, load whisper.cpp, transcribe. Exercises whatever the
    /// C++ library does on this machine. Ignored: downloads half a gigabyte.
    #[test]
    #[ignore]
    fn download_then_transcribe_native_smoke() {
        download(|progress| eprintln!("download {progress:.2}")).expect("model should download");
        // A second of tone in a wav; the words don't matter, the native
        // decode + inference path is what's under test.
        let rate = 16_000u32;
        let samples: Vec<i16> = (0..rate)
            .map(|i| {
                (f64::from(i) / f64::from(rate) * 440. * 2. * std::f64::consts::PI).sin() as f32
                    * 12_000.
            })
            .map(|v| v as i16)
            .collect();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + samples.len() as u32 * 2).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
        for sample in samples {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        let path = std::env::temp_dir().join("unabridged-whisper-smoke.wav");
        std::fs::write(&path, wav).unwrap();
        let lines = transcribe(selected(), &path, 0., 1., "en-US", None, &|| false, |_| {})
            .expect("transcription should not crash");
        eprintln!("transcribed {} lines", lines.len());
    }

    /// Times inference on a minute of audio, separate from model loading.
    /// Ignored: needs the half-gigabyte model.
    #[test]
    #[ignore]
    fn transcription_speed_benchmark() {
        if std::env::var("WHISPER_BENCH_SMALL").is_ok() {
            // Directly, unlike select(): no thread deleting the other model.
            SELECTED.store(1, Ordering::Relaxed);
        }
        prepare_environment();
        if download(|_| {}).is_err() {
            eprintln!("no model, skipping");
            return;
        }
        let seconds = 60u32;
        let path = if let Ok(custom) = std::env::var("WHISPER_BENCH_AUDIO") {
            PathBuf::from(custom)
        } else {
            let rate = 16_000u32;
            let samples: Vec<i16> = (0..rate * seconds)
                .map(|i| {
                    (f64::from(i) / f64::from(rate) * 440. * 2. * std::f64::consts::PI).sin() as f32
                        * 12_000.
                })
                .map(|v| v as i16)
                .collect();
            let mut wav = Vec::new();
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36u32 + samples.len() as u32 * 2).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&rate.to_le_bytes());
            wav.extend_from_slice(&(rate * 2).to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
            for sample in samples {
                wav.extend_from_slice(&sample.to_le_bytes());
            }
            let path = std::env::temp_dir().join("unabridged-whisper-bench.wav");
            std::fs::write(&path, wav).unwrap();
            path
        };
        // Warm the model once so the timing is inference, not loading.
        let end = f64::from(seconds);
        let load_start = std::time::Instant::now();
        transcribe(selected(), &path, 0., 10., "en-US", None, &|| false, |_| {}).expect("warmup");
        let warmup_secs = load_start.elapsed().as_secs_f64();
        let start = std::time::Instant::now();
        let mut first_line_secs = None;
        let lines = transcribe(selected(), &path, 0., end, "en-US", None, &|| false, |_| {
            first_line_secs.get_or_insert_with(|| start.elapsed().as_secs_f64());
        })
        .expect("benchmark");
        let elapsed = start.elapsed().as_secs_f64();
        let backend = if gpu_disabled() { "CPU" } else { "GPU" };
        eprintln!(
            "BENCH [{backend}, model={}]: warmup={warmup_secs:.2}s, first_line={}, total={elapsed:.2}s ({:.2}x realtime), lines={}",
            selected().id(),
            first_line_secs.map_or_else(|| "none".into(), |t| format!("{t:.2}s")),
            f64::from(seconds) / elapsed,
            lines.len()
        );
        if let Some(first) = lines.first() {
            eprintln!(
                "  sample[0]: [{:.2}..{:.2}] {}",
                first.start, first.end, first.text
            );
        }
        shutdown();
    }

    /// Splits read along's latency into model load and each window's
    /// inference, on real audio. `WHISPER_BENCH_AUDIO` is required;
    /// `WHISPER_BENCH_MODEL=turbo|small`, `UNABRIDGED_WHISPER_CPU=1`.
    #[test]
    #[ignore]
    fn read_along_latency_profile() {
        let Ok(audio) = std::env::var("WHISPER_BENCH_AUDIO") else {
            eprintln!("WHISPER_BENCH_AUDIO not set, skipping");
            return;
        };
        let turbo = std::env::var("WHISPER_BENCH_MODEL").is_ok_and(|m| m == "turbo");
        SELECTED.store(if turbo { 0 } else { 1 }, Ordering::Relaxed);
        prepare_environment();
        download(|_| {}).expect("model downloads");
        eprintln!("system: {}", whisper_rs::print_system_info());
        let start = std::time::Instant::now();
        let loaded = load_model(selected()).expect("model loads");
        let gpu = loaded.using_gpu;
        *CONTEXT.lock().unwrap() = Some(loaded);
        eprintln!(
            "PROFILE model={} gpu={gpu} threads={} load={:.2}s",
            selected().id(),
            thread_count(gpu),
            start.elapsed().as_secs_f64()
        );
        let start = std::time::Instant::now();
        let mut last = None;
        transcribe(
            selected(),
            Path::new(&audio),
            0.,
            70.,
            "en-US",
            None,
            &|| false,
            |line| {
                if last != Some(line.end) {
                    eprintln!(
                        "  +{:.2}s line ends at {:.1}s: {}",
                        start.elapsed().as_secs_f64(),
                        line.end,
                        line.text
                    );
                    last = Some(line.end);
                }
            },
        )
        .expect("transcribes");
        eprintln!(
            "PROFILE total={:.2}s for 70s",
            start.elapsed().as_secs_f64()
        );
        shutdown();
    }

    #[test]
    fn only_languages_the_model_handles_are_offered() {
        assert_eq!(language("en-US").unwrap(), "en");
        assert_eq!(language("yue-CN").unwrap(), "zh");
        assert!(language("ml-IN").is_err());
        assert!(language("hi-IN").is_err());
    }

    #[test]
    fn a_stray_core_coder_flag_is_cleared_for_aac_lc() {
        let mut params = symphonia::core::codecs::CodecParameters::new();
        params.with_extra_data(vec![0x12, 0x12].into_boxed_slice());
        assert_eq!(
            decoder_params(&params).extra_data.as_deref(),
            Some(&[0x12, 0x10][..])
        );
        // HE-AAC and longer configs are left alone.
        params.with_extra_data(vec![0x13, 0x12, 0x56, 0xe5].into_boxed_slice());
        assert_eq!(
            decoder_params(&params).extra_data.as_deref(),
            Some(&[0x13, 0x12, 0x56, 0xe5][..])
        );
    }

    #[test]
    fn prefetch_runs_only_when_idle() {
        let foreground = AtomicUsize::new(0);
        let context = Mutex::new(());
        let prefetch = Request::new(&foreground, true, &|| false);
        assert!(prefetch.check().is_ok());
        drop(prefetch.lock(&context).unwrap());

        let guard = context.lock().unwrap();
        assert!(prefetch.lock(&context).is_err());
        drop(guard);

        let first = Request::new(&foreground, false, &|| false);
        let second = Request::new(&foreground, false, &|| false);
        assert!(prefetch.lock(&context).is_err());
        assert!(first.lock(&context).is_ok());
        drop(first);
        assert!(prefetch.check().is_err());
        drop(second);
        assert!(prefetch.lock(&context).is_ok());
    }

    #[test]
    fn prefetch_yields_at_next_window_to_waiting_foreground() {
        let foreground = AtomicUsize::new(0);
        let context = Mutex::new(());
        let prefetch = Request::new(&foreground, true, &|| false);
        std::thread::scope(|scope| {
            let guard = prefetch.lock(&context).unwrap();
            let (started, waiting) = std::sync::mpsc::channel();
            let foreground = &foreground;
            let context = &context;
            let worker = scope.spawn(move || {
                let request = Request::new(foreground, false, &|| false);
                started.send(()).unwrap();
                let _guard = request.lock(context).unwrap();
                assert!(request.check().is_ok());
            });
            waiting.recv().unwrap();
            let next_window = (|| -> Result<()> {
                let _guard = guard;
                prefetch.check()?;
                panic!("Prefetch must not start another window");
            })();
            assert!(next_window.is_err());
            worker.join().unwrap();
        });
        assert_eq!(foreground.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn selects_audio_after_chapter_tracks() {
        use symphonia::core::codecs::{CODEC_TYPE_AAC, CodecParameters};
        let mut audio = CodecParameters::new();
        audio.codec = CODEC_TYPE_AAC;
        audio.sample_rate = Some(44_100);
        let tracks = [
            Track::new(1, CodecParameters::new()),
            Track::new(2, audio.clone()),
        ];
        assert_eq!(audio_track(&tracks).unwrap().id, 2);
        assert!(audio_track(&[]).is_err());
        assert!(audio_track(&tracks[..1]).is_err());
        audio.sample_rate = Some(0);
        assert!(audio_track(&[Track::new(3, audio)]).is_err());
    }
    #[test]
    fn locales() {
        assert_eq!(language("en-US").unwrap(), "en");
        assert_eq!(language("zh_TW").unwrap(), "zh");
        assert_eq!(language("yue-CN").unwrap(), "zh");
        assert_eq!(language("YUE-HK").unwrap(), "zh");
        assert!(language("").is_err());
        assert!(language("not-a-language").is_err());
    }
    #[test]
    fn resampling() {
        assert!(resample(&[], 44_100).is_empty());
        let output = resample(&vec![0.5; 48_000], 48_000);
        assert_eq!(output.len(), 16_000);
        assert!(output.iter().all(|x| (*x - 0.5).abs() < 0.0001));
        assert_eq!(resample(&[0.1, 0.2], 16_000), vec![0.1, 0.2]);
    }
    #[test]
    fn segment_offsets() {
        let line = absolute_line(123.5, 100, 400, 126., "words".into());
        assert_eq!(line.start, 124.5);
        assert_eq!(line.end, 126.);
    }
    #[test]
    fn invalid_ranges_and_missing_audio() {
        let path = Path::new("missing-readalong-test-audio.m4a");
        for (from, to) in [(0., 0.), (-1., 2.), (f64::NAN, 2.), (0., f64::INFINITY)] {
            assert!(
                transcribe(selected(), path, from, to, "en-US", None, &|| false, |_| {}).is_err()
            );
        }
        assert!(transcribe(selected(), path, 0., 10., "en-US", None, &|| false, |_| {}).is_err());
    }

    #[test]
    fn urls_pin_revision_and_parse_content_range() {
        assert!(Model::Turbo.url().contains(HF_REVISION));
        assert!(Model::Small.url().contains(HF_REVISION));
        assert!(!Model::Turbo.url().contains("/resolve/main/"));
        assert_eq!(parse_content_range_start("bytes 0-1023/4096"), Some(0));
        assert_eq!(
            parse_content_range_start("bytes 8388608-16777215/264464607"),
            Some(8_388_608)
        );
        assert_eq!(parse_content_range_start("items 0-10/20"), None);
    }

    #[test]
    fn download_resumes_existing_part_and_verifies_sha256() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let payload: Vec<u8> = (0..1024u32).map(|i| (i % 251) as u8).collect();
        let expected_sha = hex::encode(Sha256::digest(&payload));
        let dir = std::env::temp_dir().join(format!(
            "unabridged-whisper-resume-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("model.bin.part");
        let final_path = dir.join("model.bin");
        // Seed half the file as if an earlier download dropped mid-transfer.
        std::fs::write(&part, &payload[..512]).unwrap();

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let served = payload.clone();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req = [0u8; 2048];
                let n = socket.read(&mut req).await.unwrap();
                let req_str = String::from_utf8_lossy(&req[..n]);
                assert!(
                    req_str.to_ascii_lowercase().contains("range: bytes=512-1023"),
                    "expected resumed Range header, got:\n{req_str}"
                );
                let body = &served[512..];
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 512-1023/1024\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                socket.write_all(header.as_bytes()).await.unwrap();
                socket.write_all(body).await.unwrap();
            });

            let mut seen_progress = Vec::new();
            let url = format!("http://{addr}/model.bin");
            download_and_verify(
                &url,
                payload.len() as u64,
                &expected_sha,
                &part,
                &final_path,
                &mut |p| seen_progress.push(p),
            )
            .await
            .unwrap();
            server.await.unwrap();
            assert!(seen_progress.first().is_some_and(|&p| (p - 0.5).abs() < 0.01));
            assert_eq!(seen_progress.last().copied(), Some(1.0));
        });

        assert!(!part.exists());
        assert_eq!(std::fs::read(&final_path).unwrap(), payload);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_mismatch_removes_corrupted_part() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let payload = b"corrupted payload bytes".to_vec();
        let dir = std::env::temp_dir().join(format!(
            "unabridged-whisper-badhash-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("model.bin.part");
        let final_path = dir.join("model.bin");

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let served = payload.clone();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req = [0u8; 2048];
                let _ = socket.read(&mut req).await.unwrap();
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    served.len()
                );
                socket.write_all(header.as_bytes()).await.unwrap();
                socket.write_all(&served).await.unwrap();
            });

            let url = format!("http://{addr}/model.bin");
            let err = download_and_verify(
                &url,
                payload.len() as u64,
                "0000000000000000000000000000000000000000000000000000000000000000",
                &part,
                &final_path,
                &mut |_| {},
            )
            .await
            .unwrap_err();
            server.await.unwrap();
            assert!(err.to_string().contains("checksum"));
        });

        assert!(!part.exists());
        assert!(!final_path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn thread_count_respects_gpu_and_cpu_caps() {
        let gpu_threads = thread_count(true);
        let cpu_threads = thread_count(false);
        assert!((1..=4).contains(&gpu_threads));
        assert!((1..=8).contains(&cpu_threads));
        assert!(cpu_threads >= gpu_threads);
    }
}
