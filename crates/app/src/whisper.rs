//! Downloadable, local Whisper transcription for machines without Apple SpeechAnalyzer.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use anyhow::{Context, Result, ensure};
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

/// The multilingual whisper.cpp models read along can download. Only the
/// chosen one is kept on disk.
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
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}",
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

/// Uses `model` from now on, and deletes the other models' files (and the
/// base model earlier versions downloaded) so only one is on disk. The
/// deleting happens on its own thread: it waits for any model download, and
/// this is called from the main thread.
pub fn select(model: Model) {
    let index = Model::ALL.iter().position(|m| *m == model).unwrap_or(0);
    SELECTED.store(index as u8, Ordering::Relaxed);
    std::thread::spawn(move || remove_other_models(model));
}

fn remove_other_models(model: Model) {
    let Ok(_guard) = MODEL_IO.lock() else {
        return;
    };
    // A newer choice has its own thread; leave the deleting to it.
    if selected() != model {
        return;
    }
    let Ok(directory) = models_directory() else {
        return;
    };
    let others = Model::ALL
        .into_iter()
        .filter(|other| *other != model)
        .map(Model::file)
        .chain(["ggml-base-q8_0.bin".to_string()]);
    for file in others {
        let _ = std::fs::remove_file(directory.join(&file));
        let _ = std::fs::remove_file(directory.join(format!("{file}.part")));
    }
}

struct LoadedModel {
    model: Model,
    // Dropped before `context` (fields drop in declaration order).
    state: whisper_rs::WhisperState,
    context: WhisperContext,
}

static CONTEXT: Mutex<Option<LoadedModel>> = Mutex::new(None);
static MODEL_IO: Mutex<()> = Mutex::new(());
static LOGGING: std::sync::Once = std::sync::Once::new();
static FOREGROUND_REQUESTS: AtomicUsize = AtomicUsize::new(0);
/// Set when the app quits: every transcription stops, even mid-window.
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

struct Request<'a> {
    foreground: &'a AtomicUsize,
    prefetch: bool,
    /// Nobody wants the result any more (read along moved on): stop at the
    /// next window so a newer request gets the engine.
    stop: &'a dyn Fn() -> bool,
}

impl<'a> Request<'a> {
    fn new(foreground: &'a AtomicUsize, prefetch: bool, stop: &'a dyn Fn() -> bool) -> Self {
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

    fn check(&self) -> Result<()> {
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

    fn lock<'b, T>(&self, context: &'b Mutex<T>) -> Result<MutexGuard<'b, T>> {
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

fn models_directory() -> Result<PathBuf> {
    Ok(crate::paths::support()?.join("Models"))
}

fn model_path(model: Model) -> Result<PathBuf> {
    Ok(models_directory()?.join(model.file()))
}

/// Inspect the downloaded model without loading it into memory.
pub fn status() -> Result<Status> {
    Ok(
        if model_path(selected())?
            .metadata()
            .is_ok_and(|m| m.len() == selected().size())
        {
            Status::Ready
        } else {
            Status::NotDownloaded
        },
    )
}

/// Download and verify the model, reporting progress from zero to one.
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
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            // A stalled connection fails instead of waiting forever; a slow
            // one that keeps sending is fine.
            let client = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(30))
                .read_timeout(std::time::Duration::from_secs(60))
                .build()?;
            let mut response = client.get(model.url()).send().await?.error_for_status()?;
            let mut file = std::fs::File::create(&part)?;
            let mut hash = Sha256::new();
            let mut received = 0u64;
            while let Some(chunk) = response.chunk().await? {
                received += chunk.len() as u64;
                ensure!(
                    received <= model.size(),
                    "Speech model exceeds expected size"
                );
                hash.update(&chunk);
                file.write_all(&chunk)?;
                progress(received as f32 / model.size() as f32);
            }
            ensure!(received == model.size(), "Incomplete speech model download");
            ensure!(
                hex::encode(hash.finalize()) == model.sha256(),
                "Speech model checksum mismatch"
            );
            file.sync_all()?;
            drop(file);
            if path.exists() {
                std::fs::remove_file(&path)?;
            }
            std::fs::rename(&part, &path)?;
            Ok(())
        });
    if result.is_err() {
        let _ = std::fs::remove_file(part);
    }
    result
}

/// Remove the downloaded model and release its in-memory context.
pub fn remove() -> Result<()> {
    let _guard = MODEL_IO
        .lock()
        .map_err(|_| anyhow::anyhow!("Model download lock failed"))?;
    let mut context = CONTEXT
        .lock()
        .map_err(|_| anyhow::anyhow!("Speech engine lock failed"))?;
    *context = None;
    match std::fs::remove_file(model_path(selected())?) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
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

// A polyphase windowed-sinc low-pass filter avoids aliasing when reducing
// audiobook sample rates, without recomputing trig functions per sample.
fn resample(input: &[f32], rate: u32) -> Vec<f32> {
    if rate == 16_000 || input.is_empty() {
        return input.to_vec();
    }
    const PHASES: usize = 256;
    const RADIUS: isize = 8;
    const TAPS: usize = (RADIUS * 2) as usize;
    let count = (input.len() as u64 * 16_000 / u64::from(rate)) as usize;
    if count == 0 {
        return Vec::new();
    }
    let cutoff = (16_000. / f64::from(rate)).min(1.) * 0.92;
    let mut table = vec![0f32; PHASES * TAPS];
    for phase in 0..PHASES {
        let frac = phase as f64 / PHASES as f64;
        let row = &mut table[phase * TAPS..(phase + 1) * TAPS];
        let mut weight = 0.;
        for (tap, slot) in row.iter_mut().enumerate() {
            let distance = frac - (tap as isize - RADIUS + 1) as f64;
            let x = std::f64::consts::PI * distance * cutoff;
            let sinc = if x.abs() < 1e-10 { 1. } else { x.sin() / x };
            let window = 0.5 + 0.5 * (std::f64::consts::PI * distance / RADIUS as f64).cos();
            let w = sinc * window;
            *slot = w as f32;
            weight += w;
        }
        let inv = (1. / weight) as f32;
        for w in row {
            *w *= inv;
        }
    }
    let step = f64::from(rate) / 16_000.;
    let len = input.len();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let position = i as f64 * step;
        let center = position.floor() as isize;
        let frac = position - center as f64;
        let phase = ((frac * PHASES as f64) as usize).min(PHASES - 1);
        let row = &table[phase * TAPS..(phase + 1) * TAPS];
        let start = center - RADIUS + 1;
        if start >= 0 && (start as usize + TAPS) <= len {
            let slice = &input[start as usize..start as usize + TAPS];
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

fn absolute_line(offset: f64, start: i64, end: i64, limit: f64, text: String) -> Line {
    Line {
        start: (offset + start as f64 * 0.01).min(limit),
        end: (offset + end as f64 * 0.01).min(limit),
        text,
    }
}

fn audio_track(tracks: &[Track]) -> Result<&Track> {
    tracks
        .iter()
        .find(|track| {
            track.codec_params.codec != CODEC_TYPE_NULL
                && track.codec_params.sample_rate.is_some_and(|rate| rate > 0)
        })
        .context("No audio track")
}

/// Decode and transcribe a range, streaming absolute-time segments after each window.
pub fn transcribe(
    path: &Path,
    from: f64,
    to: f64,
    locale: &str,
    stop: &dyn Fn() -> bool,
    on_line: impl FnMut(Line),
) -> Result<Vec<Line>> {
    let request = Request::new(&FOREGROUND_REQUESTS, false, stop);
    transcribe_with_request(path, from, to, locale, on_line, &request)
}

/// Prefetch only while the engine is idle, yielding between windows to live read along.
pub fn prefetch(
    path: &Path,
    from: f64,
    to: f64,
    locale: &str,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Line>> {
    let request = Request::new(&FOREGROUND_REQUESTS, true, stop);
    transcribe_with_request(path, from, to, locale, |_| {}, &request)
}

fn transcribe_with_request(
    path: &Path,
    from: f64,
    to: f64,
    locale: &str,
    mut on_line: impl FnMut(Line),
    request: &Request<'_>,
) -> Result<Vec<Line>> {
    request.check()?;
    ensure!(
        from.is_finite() && to.is_finite() && from >= 0. && to > from,
        "Invalid transcription range"
    );
    let language = language(locale)?;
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
    let mut rate = track
        .codec_params
        .sample_rate
        .context("No audio sample rate")?;
    ensure!(rate > 0, "Invalid audio sample rate");
    let mut rate_known = false;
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
    let mut context = request.lock(&CONTEXT)?;
    let model = selected();
    if context.as_ref().is_none_or(|loaded| loaded.model != model) {
        LOGGING.call_once(whisper_rs::install_logging_hooks);
        // Free the old model before loading the new one.
        *context = None;
        let path = model_path(model)?;
        let mut ctx_params = WhisperContextParameters::default();
        // Flash attention cuts encoder/decoder attention memory and speeds up
        // both CPU (AVX2/NEON) and GPU (Metal/Vulkan) inference.
        ctx_params.flash_attn(true);
        let loaded = WhisperContext::new_with_params(
            path.to_str().context("Invalid model path")?,
            ctx_params,
        )?;
        let state = loaded.create_state()?;
        *context = Some(LoadedModel {
            model,
            state,
            context: loaded,
        });
    }
    let loaded = context.as_mut().context("Speech engine unavailable")?;
    let state = &mut loaded.state;
    // Keep `context` alive while its state runs.
    let _ = &loaded.context;
    // Inference is memory-bandwidth-bound: hyperthread siblings sharing a
    // core's execution units and the memory bus cost more than they add, and
    // above 8 threads synchronization overhead outweighs gains on Whisper's
    // small matrices. Measured on a 6-core/12-thread Ryzen: 0.78x realtime at
    // 6 threads against 0.40x at 11.
    let threads = std::env::var("WHISPER_THREADS")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or_else(|| num_cpus::get_physical().clamp(1, 8) as i32);
    let mut lines = Vec::new();
    let mut infer = |resampled: &[f32], offset: f64| -> Result<()> {
        request.check()?;
        if resampled.is_empty() {
            return Ok(());
        }
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(&language));
        params.set_n_threads(threads);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_no_context(true);
        // Disable Whisper's multi-pass temperature fallback loop (default 0.2
        // retries the entire decoder up to 5x on pauses or chapter intros).
        params.set_temperature_inc(0.0);
        // Shorter windows (like the 10 s first chunk or a short chapter tail)
        // don't need the encoder to process 20 s of zero padding.
        if resampled.len() < 24 * 16_000 {
            let frames = (resampled.len() / 320) as i32 + 96;
            let ctx = ((frames + 63) / 64 * 64).clamp(256, 1500);
            if ctx < 1500 {
                params.set_audio_ctx(ctx);
            }
        }
        // Quitting, switching chapters, or foreground preemption shouldn't
        // wait for the rest of a 30-second window. The raw callback, not
        // whisper-rs's `set_abort_callback_safe`: that one reads its boxed
        // closure back as the wrong type and crashes.
        // SAFETY: `should_abort` only reads `QUITTING` and `request`, which
        // stays live for the duration of `state.full`.
        unsafe {
            params.set_abort_callback(Some(should_abort));
            params.set_abort_callback_user_data((request as *const Request<'_>).cast_mut().cast());
        }
        state.full(params, resampled)?;
        request.check()?;
        for segment in state.as_iter() {
            let line = absolute_line(
                offset,
                segment.start_timestamp(),
                segment.end_timestamp(),
                to,
                segment.to_str_lossy()?.trim().to_string(),
            );
            if line.start < line.end && !line.text.is_empty() {
                on_line(line.clone());
                lines.push(line);
            }
        }
        Ok(())
    };
    // Overlap Symphonia AAC/MP3 decoding + 16 kHz polyphase resampling with
    // Whisper inference so the engine never idles between windows. A 1-slot
    // bounded channel caps buffered PCM at ~2 MB.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let is_prefetch = request.prefetch;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(Vec<f32>, f64)>>(1);
    std::thread::scope(|scope| -> Result<()> {
        scope.spawn(|| {
            let mut samples = Vec::new();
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
                    let channels = decoded.spec().channels.count();
                    if !rate_known {
                        rate = decoded.spec().rate;
                        rate_known = true;
                    }
                    ensure!(
                        channels > 0 && rate > 0 && decoded.spec().rate == rate,
                        "Audio format changed during transcription"
                    );
                    let mut buffer =
                        SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
                    buffer.copy_interleaved_ref(decoded);
                    for (index, frame) in buffer.samples().chunks(channels).enumerate() {
                        let time = packet_start + index as f64 / f64::from(rate);
                        if time >= from && time < to {
                            samples.push(frame.iter().sum::<f32>() / channels as f32);
                        }
                    }
                    loop {
                        let window_secs = if first_window { 10usize } else { 30usize };
                        let window = rate as usize * window_secs;
                        if samples.len() < window {
                            break;
                        }
                        let resampled = resample(&samples[..window], rate);
                        samples.drain(..window);
                        let chunk_offset = offset;
                        offset += window_secs as f64;
                        first_window = false;
                        if tx.send(Ok((resampled, chunk_offset))).is_err() {
                            return Ok(());
                        }
                    }
                }
                if !samples.is_empty() && !cancel.load(Ordering::Relaxed) {
                    let resampled = resample(&samples, rate);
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
    })?;
    Ok(lines)
}

/// Some Audible AAC-LC files set "depends on core coder" in their two-byte
/// AudioSpecificConfig without the delay that should follow. Apple's decoder
/// ignores it; Symphonia stops with "unexpected end of bitstream". The flag
/// means nothing for AAC-LC, so it's cleared.
fn decoder_params(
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
        let lines = transcribe(&path, 0., 1., "en-US", &|| false, |_| {})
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
        if download(|_| {}).is_err() {
            eprintln!("no model, skipping");
            return;
        }
        let rate = 16_000u32;
        let seconds = 60u32;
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
        // Warm the model once so the timing is inference, not loading.
        let end = f64::from(seconds);
        transcribe(&path, 0., end, "en-US", &|| false, |_| {}).expect("warmup");
        let start = std::time::Instant::now();
        transcribe(&path, 0., end, "en-US", &|| false, |_| {}).expect("benchmark");
        let elapsed = start.elapsed().as_secs_f64();
        eprintln!(
            "BENCH: {seconds}s of audio transcribed in {elapsed:.1}s ({:.2}x realtime)",
            f64::from(seconds) / elapsed
        );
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
            assert!(transcribe(path, from, to, "en-US", &|| false, |_| {}).is_err());
        }
        assert!(transcribe(path, 0., 10., "en-US", &|| false, |_| {}).is_err());
    }
}
