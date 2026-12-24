//! Reads an audiobook file's tags, length and cover with Symphonia, where
//! there is no AVFoundation (Windows and Linux). Chapters come from
//! [super::chapters], which reads the same file.

use std::path::Path;

use anyhow::Context as _;
use symphonia::core::{
    codecs::{CODEC_TYPE_MP3, CodecParameters},
    formats::{FormatOptions, FormatReader},
    io::MediaSourceStream,
    meta::{MetadataOptions, MetadataRevision, StandardTagKey, StandardVisualKey},
    probe::Hint,
};

use super::Metadata;

/// An audio file opened for reading, on its audio track.
pub(super) struct Audio {
    pub format: Box<dyn FormatReader>,
    pub track: u32,
    pub params: CodecParameters,
    tags: Vec<MetadataRevision>,
}

/// Opens `path`. With `gapless`, the silence an MP3 encoder added at either
/// end is left out.
pub(super) fn open(path: &Path, gapless: bool) -> anyhow::Result<Audio> {
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let file = std::fs::File::open(path)?;
    let mut probed = symphonia::default::get_probe().format(
        &hint,
        MediaSourceStream::new(Box::new(file), Default::default()),
        &FormatOptions {
            enable_gapless: gapless,
            ..Default::default()
        },
        &MetadataOptions::default(),
    )?;
    // Tags before the audio (ID3) are found by the probe, the rest by the
    // format's own reader.
    let mut tags = Vec::new();
    tags.extend(
        probed
            .metadata
            .get()
            .and_then(|found| found.current().cloned()),
    );
    let mut format = probed.format;
    tags.extend(format.metadata().skip_to_latest().cloned());
    let track = crate::whisper::audio_track(format.tracks())?;
    let (track, params) = (track.id, track.codec_params.clone());
    Ok(Audio {
        format,
        track,
        params,
        tags,
    })
}

impl Audio {
    fn seconds(&self, frames: u64) -> Option<f64> {
        let base = self.params.time_base?;
        Some(frames as f64 * f64::from(base.numer) / f64::from(base.denom))
    }

    /// The length the file's header gives, or an estimate for an MP3 or AAC
    /// file without one.
    pub(super) fn declared_seconds(&self) -> Option<f64> {
        self.seconds(self.params.n_frames?)
    }

    /// The length of the audio that is really there, by going through it.
    fn counted_seconds(mut self) -> Option<f64> {
        let mut frames = 0;
        while let Ok(packet) = self.format.next_packet() {
            if packet.track_id() == self.track {
                frames += packet.dur();
            }
        }
        self.seconds(frames)
    }
}

/// How long the file plays, in seconds. A part's length places every part
/// after it, so an estimate won't do.
fn length(path: &Path, audio: &Audio) -> anyhow::Result<f64> {
    let declared = audio.declared_seconds();
    let raw_aac = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("aac"));
    if audio.params.codec != CODEC_TYPE_MP3 && !raw_aac {
        return declared.context("No audio length");
    }
    let counted = open(path, false)?
        .counted_seconds()
        .context("No audio length")?;
    // The header leaves out the encoder's padding, up to a few frames. A
    // larger difference means it is wrong, as in files joined end to end.
    Ok(declared
        .filter(|declared| (0. ..0.15).contains(&(counted - declared)))
        .unwrap_or(counted))
}

/// "3" of "3/12".
fn number(text: &str) -> u32 {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse().unwrap_or(0).min(65_535)
}

/// The tags, and the cover written to `cover` when the file holds one.
pub(super) fn metadata(path: &Path, cover: &Path) -> anyhow::Result<Metadata> {
    let audio = open(path, true)?;
    let duration = length(path, &audio)?;
    let first = |keys: &[StandardTagKey]| {
        keys.iter().find_map(|key| {
            audio
                .tags
                .iter()
                .flat_map(MetadataRevision::tags)
                .filter(|tag| tag.std_key == Some(*key))
                .map(|tag| tag.value.to_string().trim_matches('\0').trim().to_owned())
                .find(|value| !value.is_empty())
        })
    };
    let markers = audio
        .tags
        .iter()
        .flat_map(MetadataRevision::tags)
        .map(|tag| tag.value.to_string())
        .find(|value| value.contains("<Markers>"));
    let art = || audio.tags.iter().flat_map(MetadataRevision::visuals);
    let picture = art()
        .find(|visual| visual.usage == Some(StandardVisualKey::FrontCover))
        .or_else(|| art().next())
        .filter(|visual| !visual.data.is_empty());
    Ok(Metadata {
        track: first(&[StandardTagKey::TrackNumber]).map_or(0, |n| number(&n)),
        disc: first(&[StandardTagKey::DiscNumber]).map_or(0, |n| number(&n)),
        title: first(&[StandardTagKey::TrackTitle]),
        album: first(&[StandardTagKey::Album]),
        author: first(&[StandardTagKey::Artist, StandardTagKey::AlbumArtist]),
        narrator: first(&[StandardTagKey::Composer]),
        duration,
        chapters: Vec::new(),
        markers,
        cover: picture.is_some_and(|visual| std::fs::write(cover, &visual.data).is_ok()),
    })
}
