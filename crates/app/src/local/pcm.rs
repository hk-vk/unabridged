//! A book's audio decoded to one run of samples, across every file it is
//! split into. Windows and Linux play split books from this: with a single
//! timeline there is nothing to join, and no gap where one file ends.

use anyhow::Context as _;
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CODEC_TYPE_MP3, Decoder, DecoderOptions},
    errors::Error,
    formats::{SeekMode, SeekTo},
    units::Time,
};

use super::{AudioPart, reader};

pub struct Pcm {
    parts: Vec<AudioPart>,
    /// The frame each part starts at, and the one the last part ends at.
    starts: Vec<u64>,
    rate: u32,
    channels: usize,
    /// The next frame to read.
    position: u64,
    /// The part being read, and its place in `parts`.
    current: Option<(usize, Part)>,
}

impl Pcm {
    pub fn open(parts: &[AudioPart]) -> anyhow::Result<Self> {
        let first = Part::open(parts.first().context("This book has no audio")?, 0., None)?;
        let (rate, channels) = (first.rate, first.channels);
        let frames = |ms: u64| ms * u64::from(rate) / 1000;
        let mut starts: Vec<u64> = parts.iter().map(|part| frames(part.start_ms)).collect();
        starts.extend(parts.last().map(|p| frames(p.start_ms + p.length_ms)));
        Ok(Self {
            parts: parts.to_vec(),
            starts,
            rate,
            channels,
            position: 0,
            current: Some((0, first)),
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> u16 {
        self.channels as u16
    }

    pub fn duration(&self) -> f64 {
        self.seconds(self.end())
    }

    /// Where the next samples read belong, in seconds.
    pub fn position(&self) -> f64 {
        self.seconds(self.position)
    }

    pub fn seek(&mut self, seconds: f64) {
        let frame = (seconds.max(0.) * f64::from(self.rate)).round() as u64;
        let frame = frame.min(self.end());
        if frame != self.position {
            self.position = frame;
            self.current = None;
        }
    }

    /// Up to `frames` of interleaved 16-bit samples from the current place,
    /// or none at the end of the book.
    pub fn read(&mut self, frames: usize) -> anyhow::Result<Vec<i16>> {
        if self.position >= self.end() {
            return Ok(Vec::new());
        }
        let index = self.starts.partition_point(|start| *start <= self.position) - 1;
        let part = match &mut self.current {
            Some((at, part)) if *at == index => part,
            current => {
                let from = (self.position - self.starts[index]) as f64 / f64::from(self.rate);
                let part = Part::open(&self.parts[index], from, Some(self.channels))?;
                &mut current.insert((index, part)).1
            }
        };
        let want = (frames as u64).min(self.starts[index + 1] - self.position) as usize;
        let mut samples = Vec::with_capacity(want * self.channels);
        part.read(&mut samples, want, self.rate);
        // A file that stops early leaves quiet, so later parts keep their place.
        samples.resize(want * self.channels, 0);
        self.position += want as u64;
        Ok(samples)
    }

    fn end(&self) -> u64 {
        self.starts.last().copied().unwrap_or(0)
    }

    fn seconds(&self, frames: u64) -> f64 {
        frames as f64 / f64::from(self.rate)
    }
}

/// MP3 and AAC build on the packets before, so decoding starts this many
/// seconds early after a seek. Without it the first moment is noise.
const SETTLE: f64 = 0.2;

/// One file being decoded.
struct Part {
    audio: reader::Audio,
    decoder: Box<dyn Decoder>,
    /// Decoded samples not read yet, mixed to `channels`.
    queue: Vec<f32>,
    /// The next frame of `queue` to read. Between two frames when the
    /// file's rate isn't the book's.
    at: f64,
    /// The rate it decodes at. For HE-AAC that is half what the file says:
    /// Symphonia decodes only its AAC core.
    rate: u32,
    channels: usize,
    ended: bool,
}

impl Part {
    /// Opens a part `from` seconds in, mixed to `channels` or its own.
    fn open(part: &AudioPart, from: f64, channels: Option<usize>) -> anyhow::Result<Self> {
        let mut audio = reader::open(&part.path, true)
            .with_context(|| format!("Couldn’t open {}", part.path.display()))?;
        // An MP3 header that doesn't match the length found at import is
        // wrong, and would cut the audio short.
        if audio.params.codec == CODEC_TYPE_MP3
            && audio
                .declared_seconds()
                .is_none_or(|s| (s - part.length_ms as f64 / 1000.).abs() > 0.01)
        {
            audio = reader::open(&part.path, false)?;
        }
        let mut decoder = symphonia::default::get_codecs().make(
            &crate::whisper::decoder_params(&audio.params),
            &DecoderOptions::default(),
        )?;
        let mut skip = 0.;
        let mut ended = false;
        if from > 0. {
            let to = SeekTo::Time {
                time: Time::from((from - SETTLE).max(0.)),
                track_id: Some(audio.track),
            };
            match audio.format.seek(SeekMode::Accurate, to) {
                // It lands a little before `from`; the rest is skipped below.
                Ok(found) => {
                    if let Some(base) = audio.params.time_base {
                        let time = base.calc_time(found.actual_ts);
                        skip = (from - time.seconds as f64 - time.frac).max(0.);
                    }
                }
                Err(_) => ended = true,
            }
            decoder.reset();
        }
        let mut part = Self {
            audio,
            decoder,
            queue: Vec::new(),
            at: 0.,
            rate: 0,
            channels: channels.unwrap_or(0),
            ended,
        };
        while part.rate == 0 && part.decode() {}
        anyhow::ensure!(part.rate > 0 || part.ended && from > 0., "No audio found");
        part.at = skip * f64::from(part.rate);
        Ok(part)
    }

    /// Decodes one more packet. False at the end of the file.
    fn decode(&mut self) -> bool {
        while !self.ended {
            let packet = match self.audio.format.next_packet() {
                Ok(packet) if packet.track_id() == self.audio.track => packet,
                Ok(_) => continue,
                Err(_) => break,
            };
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                // One bad packet doesn't end the book.
                Err(Error::DecodeError(_)) => continue,
                Err(_) => break,
            };
            if decoded.frames() == 0 {
                continue;
            }
            let spec = *decoded.spec();
            let from = spec.channels.count();
            if self.channels == 0 {
                self.channels = from.min(2);
            }
            self.rate = spec.rate;
            let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            samples.copy_interleaved_ref(decoded);
            if from == self.channels {
                self.queue.extend_from_slice(samples.samples());
            } else {
                for frame in samples.samples().chunks_exact(from) {
                    let mixed = frame.iter().sum::<f32>() / from as f32;
                    self.queue.extend(std::iter::repeat_n(mixed, self.channels));
                }
            }
            return true;
        }
        self.ended = true;
        false
    }

    /// Adds up to `frames` at `rate` to `out`, fewer once the file ends.
    fn read(&mut self, out: &mut Vec<i16>, frames: usize, rate: u32) {
        let step = f64::from(self.rate) / f64::from(rate);
        for _ in 0..frames {
            // The frame here, and the one after when this falls between two.
            while (self.at.ceil() as usize + 1) * self.channels > self.queue.len() {
                let done = (self.at as usize * self.channels).min(self.queue.len());
                self.queue.drain(..done);
                self.at -= (done / self.channels) as f64;
                if !self.decode() {
                    return;
                }
            }
            let (here, after) = (self.at as usize, self.at.ceil() as usize);
            let between = self.at.fract() as f32;
            for channel in 0..self.channels {
                let a = self.queue[here * self.channels + channel];
                let b = self.queue[after * self.channels + channel];
                let sample = a + (b - a) * between;
                out.push((sample * 32_767.).round() as i16);
            }
            self.at += step;
        }
    }
}
