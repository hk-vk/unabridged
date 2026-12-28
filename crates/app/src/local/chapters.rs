//! Chapter lists AVFoundation doesn't read (ID3 CHAP frames, OverDrive
//! MediaMarkers, Nero chapters in MP4 files), the chapter tracks it does,
//! for Windows and Linux, and lists saved beside the
//! audio (Libby's table of contents, LibbyRip's metadata.json, cue sheets).

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde::Deserialize;

use super::{AudioPart, ChapterSource, LocalBook, LocalChapter};

/// A chapter start: its title and where it begins, in milliseconds.
pub(super) type Mark = (String, u64);

/// Turns chapter starts into chapters that cover `0..total_ms` without gaps.
/// Audio before the first start belongs to the first chapter.
pub(super) fn place(mut marks: Vec<Mark>, total_ms: u64) -> Vec<LocalChapter> {
    marks.retain(|(_, start)| *start < total_ms);
    marks.sort_by_key(|(_, start)| *start);
    marks.dedup_by_key(|(_, start)| *start);
    let chapters = marks
        .iter()
        .enumerate()
        .map(|(i, (title, start))| {
            let start_ms = if i == 0 { 0 } else { *start };
            let end = marks.get(i + 1).map_or(total_ms, |(_, next)| *next);
            LocalChapter {
                title: match title.trim() {
                    "" => format!("Chapter {}", i + 1),
                    title => title.to_owned(),
                },
                start_ms,
                length_ms: end - start_ms,
            }
        })
        .collect();
    merge(chapters)
}

/// Joins neighbours that are one chapter split across files, such as
/// "Chapter 5" followed by "Chapter 5 (continued)".
pub(super) fn merge(chapters: Vec<LocalChapter>) -> Vec<LocalChapter> {
    fn base(title: &str) -> String {
        let lower = title.trim().to_lowercase();
        let mut base = lower.as_str();
        for suffix in ["(continued)", "(cont.)", "(cont)", "continued", "cont."] {
            base = base.strip_suffix(suffix).unwrap_or(base);
        }
        base.trim_end_matches([' ', '-', ',', ':']).to_owned()
    }
    let mut merged: Vec<LocalChapter> = Vec::new();
    for chapter in chapters {
        match merged.last_mut() {
            Some(last)
                if base(&last.title) == base(&chapter.title)
                    && last.start_ms + last.length_ms == chapter.start_ms =>
            {
                last.length_ms += chapter.length_ms;
            }
            _ => merged.push(chapter),
        }
    }
    merged
}

/// A chapter name from a track title or file name, without the track
/// number, book title and author that many rips repeat in every file:
/// "01 The Covenant of Water - Intro - Chapters 1-4 - Abraham Verghese"
/// becomes "Intro - Chapters 1-4".
pub(super) fn tidy(raw: &str, album: &str, authors: &[String]) -> String {
    let book = super::title_words(album);
    let names: Vec<String> = authors.iter().map(|a| a.trim().to_lowercase()).collect();
    raw.split(" - ")
        .map(|piece| {
            let piece = piece.trim();
            let digits = piece.bytes().take_while(u8::is_ascii_digit).count();
            let rest = &piece[digits..];
            if (1..=3).contains(&digits)
                && (rest.is_empty() || rest.starts_with([' ', '.', '_', ')', '-']))
            {
                rest.trim_start_matches([' ', '.', '_', ')', '-'])
            } else {
                piece
            }
        })
        .filter(|piece| {
            !piece.is_empty()
                && !(!book.is_empty() && super::title_words(piece) == book)
                && !names.contains(&piece.to_lowercase())
        })
        .collect::<Vec<_>>()
        .join(" - ")
}

// ---- Inside one file ------------------------------------------------------

/// Chapter starts stored in the file's own tags.
pub(super) fn in_file(path: &Path, overdrive: Option<&str>) -> Vec<Mark> {
    let marks = id3(path)
        .filter(|marks| !marks.is_empty())
        .or_else(|| quicktime(path).filter(|marks| !marks.is_empty()))
        .or_else(|| nero(path))
        .unwrap_or_default();
    if marks.is_empty() {
        overdrive.map(media_markers).unwrap_or_default()
    } else {
        marks
    }
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn synchsafe(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .take(4)
        .fold(0, |n, b| (n << 7) | u32::from(b & 0x7f))
}

fn id3_frames(mut data: &[u8], version: u8) -> Vec<([u8; 4], &[u8])> {
    let mut frames = Vec::new();
    while data.len() >= 10 && data[0] != 0 {
        let id = [data[0], data[1], data[2], data[3]];
        let size = if version == 4 {
            synchsafe(&data[4..8])
        } else {
            be32(&data[4..8])
        } as usize;
        let Some(body) = data.get(10..10 + size) else {
            break;
        };
        frames.push((id, body));
        data = &data[10 + size..];
    }
    frames
}

fn id3_text(body: &[u8]) -> Option<String> {
    let (&encoding, text) = body.split_first()?;
    let utf16 = |bytes: &[u8], little: bool| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    let text = match encoding {
        0 => text.iter().map(|&b| char::from(b)).collect(),
        1 => match text {
            [0xff, 0xfe, rest @ ..] => utf16(rest, true),
            [0xfe, 0xff, rest @ ..] => utf16(rest, false),
            _ => utf16(text, true),
        },
        2 => utf16(text, false),
        3 => String::from_utf8_lossy(text).into_owned(),
        _ => return None,
    };
    Some(text.trim_matches(['\0', '\u{feff}']).trim().to_owned())
}

/// ID3v2.3 and v2.4 CHAP frames, as written by odmpy, ffmpeg and most
/// audiobook taggers.
fn id3(path: &Path) -> Option<Vec<Mark>> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0; 10];
    file.read_exact(&mut header).ok()?;
    let version = header[3];
    if &header[..3] != b"ID3" || !(3..=4).contains(&version) || header[5] & 0x80 != 0 {
        return None;
    }
    // Read no more than the file holds, whatever size the header claims.
    let size = synchsafe(&header[6..10]) as usize;
    let mut tag = Vec::new();
    file.take(size as u64).read_to_end(&mut tag).ok()?;
    if tag.len() < size {
        return None;
    }
    let start = if header[5] & 0x40 == 0 {
        0
    } else if version == 4 {
        synchsafe(tag.get(..4)?) as usize
    } else {
        be32(tag.get(..4)?) as usize + 4
    };
    let marks = id3_frames(tag.get(start..)?, version)
        .into_iter()
        .filter(|(id, _)| id == b"CHAP")
        .filter_map(|(_, body)| {
            let rest = &body[body.iter().position(|&b| b == 0)? + 1..];
            let start_ms = u64::from(be32(rest.get(..4)?));
            let title = id3_frames(rest.get(16..)?, version)
                .into_iter()
                .find(|(id, _)| id == b"TIT2")
                .and_then(|(_, body)| id3_text(body))
                .unwrap_or_default();
            Some((title, start_ms))
        })
        .collect();
    Some(marks)
}

/// The body range of the first box named `name` between `from` and `to`.
fn find_box(file: &mut std::fs::File, from: u64, to: u64, name: &[u8; 4]) -> Option<(u64, u64)> {
    let mut at = from;
    while at.checked_add(8)? <= to {
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8]).ok()?;
        let (size, header) = match u64::from(be32(&head[..4])) {
            0 => (to - at, 8),
            1 => {
                file.read_exact(&mut head[8..]).ok()?;
                (u64::from_be_bytes(head[8..16].try_into().ok()?), 16)
            }
            size => (size, 8),
        };
        let end = at.checked_add(size)?;
        if size < header || at + header > to {
            return None;
        }
        if &head[4..8] == name {
            return Some((at + header, end.min(to)));
        }
        at = end;
    }
    None
}

/// The boxes inside `data`: each one's name and body.
fn boxes(mut data: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut found = Vec::new();
    while data.len() >= 8 {
        let (size, header) = match be32(data) {
            0 => (data.len(), 8),
            1 => match data.get(8..16).and_then(|size| size.try_into().ok()) {
                Some(size) => (u64::from_be_bytes(size) as usize, 16),
                None => break,
            },
            size => (size as usize, 8),
        };
        let Some(body) = data.get(header..size) else {
            break;
        };
        found.push((&data[4..8], body));
        data = &data[size..];
    }
    found
}

/// The body of the box at `path`, such as [b"mdia", b"mdhd"].
fn at<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(data, |data, name| {
        boxes(data)
            .into_iter()
            .find(|(kind, _)| kind == name)
            .map(|(_, body)| body)
    })
}

/// The file's moov box, which describes its tracks.
fn moov(file: &mut std::fs::File) -> Option<Vec<u8>> {
    let length = file.metadata().ok()?.len();
    let (from, to) = find_box(file, 0, length, b"moov")?;
    if to - from > 256 << 20 {
        return None;
    }
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut moov = vec![0; (to - from) as usize];
    file.read_exact(&mut moov).ok()?;
    Some(moov)
}

/// Whether an MP4 file's audio is locked to the app it was bought from
/// (FairPlay's "drms" audio).
#[cfg(any(not(target_os = "macos"), test))]
pub(super) fn protected(path: &Path) -> bool {
    let Some(moov) = std::fs::File::open(path)
        .ok()
        .and_then(|mut file| moov(&mut file))
    else {
        return false;
    };
    boxes(&moov)
        .into_iter()
        .filter(|(kind, _)| kind == b"trak")
        .filter_map(|(_, track)| at(track, &[b"mdia", b"minf", b"stbl", b"stsd"]))
        // A version and a count come before the first description.
        .any(|stsd| stsd.get(12..16) == Some(b"drms"))
}

/// A chapter track: text samples in a track the audio's track points to,
/// one for each chapter, holding its title.
fn quicktime(path: &Path) -> Option<Vec<Mark>> {
    let mut file = std::fs::File::open(path).ok()?;
    let moov = moov(&mut file)?;
    let tracks: Vec<&[u8]> = boxes(&moov)
        .into_iter()
        .filter(|(kind, _)| kind == b"trak")
        .map(|(_, body)| body)
        .collect();
    let chapters = tracks
        .iter()
        .find_map(|track| at(track, &[b"tref", b"chap"]))?;
    // Some files point to a picture track as well, so take the text one.
    let track = chapters
        .as_chunks::<4>()
        .0
        .iter()
        .map(|id| be32(id))
        .find_map(|id| {
            tracks.iter().find(|track| {
                let header = at(track, &[b"tkhd"]);
                let own = header.and_then(|h| h.get(if h[0] == 1 { 20..24 } else { 12..16 }));
                let kind = at(track, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12));
                own.map(be32) == Some(id) && matches!(kind, Some(b"text" | b"sbtl"))
            })
        })?;
    let header = at(track, &[b"mdia", b"mdhd"])?;
    let scale = u64::from(be32(header.get(if header[0] == 1 {
        20..24
    } else {
        12..16
    })?));
    if scale == 0 {
        return None;
    }
    let table = at(track, &[b"mdia", b"minf", b"stbl"])?;
    // Each table is a version, a count, then its rows of 32-bit numbers.
    let rows = |name: &[u8; 4], from: usize| -> Option<Vec<u32>> {
        Some(
            at(table, &[name])?
                .get(from..)?
                .as_chunks::<4>()
                .0
                .iter()
                .map(|n| be32(n))
                .collect(),
        )
    };
    let sizes = at(table, &[b"stsz"])?;
    let count = be32(sizes.get(8..12)?) as usize;
    let sizes = match be32(sizes.get(4..8)?) {
        0 => rows(b"stsz", 12)?,
        same => vec![same; count.min(10_000)],
    };
    let chunks: Vec<u64> = match at(table, &[b"co64"]) {
        Some(wide) => wide
            .get(8..)?
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| u64::from(be32(b)) << 32 | u64::from(be32(&b[4..])))
            .collect(),
        None => rows(b"stco", 8)?.into_iter().map(u64::from).collect(),
    };
    let runs = rows(b"stsc", 8)?;
    let mut places = Vec::new();
    let mut sizes = sizes.into_iter();
    for (i, chunk) in chunks.iter().enumerate() {
        // The last run that starts at or before this chunk, counted from 1.
        let held = runs
            .as_chunks::<3>()
            .0
            .iter()
            .take_while(|run| run[0] as usize <= i + 1)
            .last()?[1];
        let mut place = *chunk;
        for size in sizes.by_ref().take(held as usize) {
            places.push((place, size));
            place += u64::from(size);
        }
    }
    let lengths = rows(b"stts", 8)?;
    let mut lengths = lengths
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|run| std::iter::repeat_n(u64::from(run[1]), run[0] as usize));
    let mut time = 0;
    let mut marks = Vec::new();
    for (place, size) in places.into_iter().take(10_000) {
        let start = time * 1000 / scale;
        time += lengths.next()?;
        let mut sample = vec![0; size.min(4096) as usize];
        file.seek(SeekFrom::Start(place)).ok()?;
        file.read_exact(&mut sample).ok()?;
        // Its length, the title, then sometimes boxes about its encoding.
        let length = usize::from(u16::from_be_bytes([*sample.first()?, *sample.get(1)?]));
        let title = sample.get(2..2 + length).unwrap_or_default();
        let encoding = match title {
            [0xff, 0xfe, ..] | [0xfe, 0xff, ..] => 1,
            _ => 3,
        };
        let title = id3_text(&[&[encoding], title].concat()).unwrap_or_default();
        marks.push((title, start));
    }
    Some(marks)
}

/// Nero chapters (moov/udta/chpl), which some MP4 audiobooks carry instead
/// of a QuickTime chapter track.
fn nero(path: &Path) -> Option<Vec<Mark>> {
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let moov = find_box(&mut file, 0, length, b"moov")?;
    let udta = find_box(&mut file, moov.0, moov.1, b"udta")?;
    let (from, to) = find_box(&mut file, udta.0, udta.1, b"chpl")?;
    if to - from > 1 << 20 {
        return None;
    }
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut body = vec![0; (to - from) as usize];
    file.read_exact(&mut body).ok()?;
    let mut at = if *body.first()? == 0 { 4 } else { 8 };
    let count = *body.get(at)?;
    at += 1;
    let mut marks = Vec::new();
    for _ in 0..count {
        let start = u64::from_be_bytes(body.get(at..at + 8)?.try_into().ok()?);
        let len = usize::from(*body.get(at + 8)?);
        let title = String::from_utf8_lossy(body.get(at + 9..at + 9 + len)?).into_owned();
        marks.push((title, start / 10_000));
        at += 9 + len;
    }
    Some(marks)
}

/// OverDrive's "<Markers><Marker><Name>…</Name><Time>m:ss.fff</Time>…" tag.
fn media_markers(xml: &str) -> Vec<Mark> {
    fn inner<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
        let start = text.find(&format!("<{tag}>"))? + tag.len() + 2;
        let end = text[start..].find(&format!("</{tag}>"))? + start;
        Some(&text[start..end])
    }
    xml.split("<Marker>")
        .skip(1)
        .filter_map(|marker| {
            let name = inner(marker, "Name")?
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&");
            Some((name.trim().to_owned(), clock_ms(inner(marker, "Time")?)?))
        })
        .collect()
}

/// "1:02:03.5", "2:03.5" or "123.5" in milliseconds.
fn clock_ms(text: &str) -> Option<u64> {
    let mut seconds = 0.;
    for piece in text.trim().split(':') {
        seconds = seconds * 60. + piece.trim().parse::<f64>().ok()?;
    }
    (seconds.is_finite() && seconds >= 0.).then(|| (seconds * 1000.).round() as u64)
}

// ---- Beside the audio -----------------------------------------------------

/// Chapters from a list saved in the book's folder, when one describes
/// this audio.
pub(super) fn beside(book: &LocalBook) -> Option<(Vec<LocalChapter>, ChapterSource)> {
    let parts = if book.parts.is_empty() {
        vec![AudioPart {
            path: book.path.clone(),
            start_ms: 0,
            length_ms: book.duration_ms,
        }]
    } else {
        book.parts.clone()
    };
    let mut folders: Vec<&Path> = parts.iter().filter_map(|part| part.path.parent()).collect();
    folders.dedup();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        let mut lists: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    ["txt", "html", "htm", "json", "cue"].contains(&e.to_ascii_lowercase().as_str())
                }) && path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 16 << 20)
            })
            .collect();
        lists.sort();
        for list in lists {
            let Ok(bytes) = std::fs::read(&list) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let cue = list
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("cue"));
            let (marks, source) = if cue {
                (cue_sheet(&text, &parts), ChapterSource::CueSheet)
            } else {
                (
                    libby(&text, &parts).or_else(|| libby_rip(&text, &parts)),
                    ChapterSource::Libby,
                )
            };
            if let Some(marks) = marks {
                let chapters = place(marks, book.duration_ms);
                if chapters.len() >= 2 {
                    return Some((chapters, source));
                }
            }
        }
    }
    None
}

/// Where each file a chapter list names begins on this book's timeline.
/// A list's own durations win when they add up to this book, since then
/// it also fits a book merged into fewer files.
fn file_starts(durations: &[f64], parts: &[AudioPart]) -> Option<Vec<u64>> {
    let total: u64 = parts.iter().map(|p| p.length_ms).sum();
    let listed: f64 = durations.iter().sum::<f64>() * 1000.;
    let close = |a: f64, b: f64| (a - b).abs() <= (b * 0.005).max(5000.);
    if durations.iter().all(|d| *d > 0.) && close(listed, total as f64) {
        let mut at = 0.;
        return Some(
            durations
                .iter()
                .map(|d| {
                    let start = at;
                    at += d * 1000.;
                    start.round() as u64
                })
                .collect(),
        );
    }
    (durations.len() == parts.len()).then(|| parts.iter().map(|p| p.start_ms).collect())
}

/// Every JSON value of type `T` that follows `"key":` in the text.
fn after_key<T: serde::de::DeserializeOwned>(text: &str, key: &str) -> Option<T> {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(found) = text[from..].find(&needle) {
        let at = from + found + needle.len();
        from = at;
        let Some(rest) = text[at..].trim_start().strip_prefix(':') else {
            continue;
        };
        if let Some(Ok(value)) = serde_json::Deserializer::from_str(rest.trim_start())
            .into_iter::<T>()
            .next()
        {
            return Some(value);
        }
    }
    None
}

#[derive(Deserialize)]
struct TocEntry {
    #[serde(default)]
    title: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    contents: Vec<TocEntry>,
}

#[derive(Deserialize)]
struct SpineEntry {
    #[serde(default, rename = "-odread-original-path")]
    original: String,
    #[serde(default, rename = "audio-duration")]
    duration: f64,
}

/// Libby's table of contents, in the page Libby saves (libby.txt,
/// openbook.json): `nav.toc` entries point at "file.mp3#seconds", and
/// `spine` lists the files in order with their lengths.
fn libby(text: &str, parts: &[AudioPart]) -> Option<Vec<Mark>> {
    let toc: Vec<TocEntry> = after_key(text, "toc")?;
    let spine: Vec<SpineEntry> = after_key(text, "spine").unwrap_or_default();
    // A spine that doesn't fit this audio belongs to another book.
    let starts = if spine.is_empty() {
        None
    } else {
        Some(file_starts(
            &spine.iter().map(|s| s.duration).collect::<Vec<_>>(),
            parts,
        )?)
    };
    fn flatten(entries: Vec<TocEntry>, out: &mut Vec<(String, String)>) {
        for entry in entries {
            out.push((entry.title, entry.path));
            flatten(entry.contents, out);
        }
    }
    let mut entries = Vec::new();
    flatten(toc, &mut entries);
    let marks: Option<Vec<Mark>> = entries
        .into_iter()
        .map(|(title, path)| {
            let (file, offset) = path.split_once('#').unwrap_or((&path, "0"));
            let offset_ms = (offset.parse::<f64>().ok()? * 1000.).round() as u64;
            let index = match &starts {
                Some(_) => spine.iter().position(|s| s.original == file)?,
                // No spine: "…Part03.mp3" is the third file.
                None => {
                    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
                    let digits: String = stem
                        .chars()
                        .rev()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    digits
                        .chars()
                        .rev()
                        .collect::<String>()
                        .parse::<usize>()
                        .ok()?
                        .checked_sub(1)?
                }
            };
            let start = match &starts {
                Some(starts) => *starts.get(index)?,
                None => parts.get(index)?.start_ms,
            };
            Some((title, start.saturating_add(offset_ms)))
        })
        .collect();
    marks.filter(|marks| marks.len() >= 2)
}

/// LibbyRip's metadata.json: `chapters` of {title, spine, offset} with
/// `spine` listing each file's duration.
fn libby_rip(text: &str, parts: &[AudioPart]) -> Option<Vec<Mark>> {
    #[derive(Deserialize)]
    struct Chapter {
        title: String,
        spine: usize,
        offset: f64,
    }
    #[derive(Deserialize)]
    struct Spine {
        duration: f64,
    }
    #[derive(Deserialize)]
    struct Metadata {
        chapters: Vec<Chapter>,
        #[serde(default)]
        spine: Vec<Spine>,
    }
    let metadata: Metadata = serde_json::from_str(text).ok()?;
    let durations: Vec<f64> = if metadata.spine.is_empty() {
        parts.iter().map(|p| p.length_ms as f64 / 1000.).collect()
    } else {
        metadata.spine.iter().map(|s| s.duration).collect()
    };
    let starts = file_starts(&durations, parts)?;
    metadata
        .chapters
        .into_iter()
        .map(|c| {
            Some((
                c.title,
                starts
                    .get(c.spine)?
                    .saturating_add((c.offset.max(0.) * 1000.).round() as u64),
            ))
        })
        .collect()
}

/// A cue sheet's TRACK / TITLE / INDEX 01 lines, on the FILE they follow.
fn cue_sheet(text: &str, parts: &[AudioPart]) -> Option<Vec<Mark>> {
    let unquote = |s: &str| s.trim().trim_matches('"').to_owned();
    let stem = |s: &str| {
        let name = s.rsplit(['/', '\\']).next().unwrap_or(s).to_lowercase();
        name.rsplit_once('.')
            .map_or(name.clone(), |(stem, _)| stem.to_owned())
    };
    let mut part: Option<&AudioPart> = None;
    let mut title = String::new();
    let mut marks = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word.to_ascii_uppercase().as_str() {
            "FILE" => {
                let name = rest.rsplit_once(' ').map_or(rest, |(name, _)| name);
                let wanted = stem(&unquote(name));
                part = parts
                    .iter()
                    .find(|p| {
                        p.path
                            .file_stem()
                            .is_some_and(|s| s.to_string_lossy().to_lowercase() == wanted)
                    })
                    .or_else(|| (parts.len() == 1).then(|| &parts[0]));
                part?;
            }
            "TRACK" => title.clear(),
            "TITLE" => title = unquote(rest),
            "INDEX" => {
                let (number, time) = rest.trim().split_once(' ')?;
                if number.trim() != "01" {
                    continue;
                }
                let fields: Vec<u64> = time
                    .trim()
                    .split(':')
                    .map(|n| n.parse().ok())
                    .collect::<Option<_>>()?;
                let [minutes, seconds, frames] = fields[..] else {
                    return None;
                };
                let offset = minutes
                    .checked_mul(60)?
                    .checked_add(seconds)?
                    .checked_mul(1000)?
                    .checked_add(frames.checked_mul(1000)? / 75)?;
                marks.push((title.clone(), part?.start_ms.saturating_add(offset)));
            }
            _ => {}
        }
    }
    (marks.len() >= 2).then_some(marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(lengths: &[u64]) -> Vec<AudioPart> {
        let mut at = 0;
        lengths
            .iter()
            .enumerate()
            .map(|(i, &length_ms)| {
                let part = AudioPart {
                    path: format!("/Book/{:02} Book.mp3", i + 1).into(),
                    start_ms: at,
                    length_ms,
                };
                at += length_ms;
                part
            })
            .collect()
    }

    #[test]
    fn file_titles_lose_repeated_book_details() {
        let authors = vec!["Abraham Verghese".to_owned()];
        let tidy = |raw| tidy(raw, "The Covenant of Water", &authors);
        assert_eq!(
            tidy("01 The Covenant of Water - Intro - Chapters 1-4 - Abraham Verghese"),
            "Intro - Chapters 1-4"
        );
        assert_eq!(
            tidy("29 The Covenant of Water - Chapter 84 - Acknowledgements - Notes"),
            "Chapter 84 - Acknowledgements - Notes"
        );
        assert_eq!(tidy("Chapter 12"), "Chapter 12");
        assert_eq!(tidy("1984 - Part One"), "1984 - Part One");
        assert_eq!(tidy("07"), "");
    }

    #[test]
    fn libby_toc_maps_files_and_offsets() {
        let page = r#"<script>x = {"nav":{"toc":[
            {"title":"Chapter 1","path":"{G}Fmt425-Part01.mp3"},
            {"title":"Chapter 2","path":"{G}Fmt425-Part01.mp3#60"},
            {"title":"Chapter 3","path":"{G}Fmt425-Part02.mp3#30.5"}]},
            "spine":[{"audio-duration":100,"-odread-original-path":"{G}Fmt425-Part01.mp3"},
                     {"audio-duration":200,"-odread-original-path":"{G}Fmt425-Part02.mp3"}]};</script>"#;
        let split = place(libby(page, &parts(&[100_000, 200_000])).unwrap(), 300_000);
        let starts: Vec<_> = split
            .iter()
            .map(|c| (c.title.as_str(), c.start_ms, c.length_ms))
            .collect();
        assert_eq!(
            starts,
            [
                ("Chapter 1", 0, 60_000),
                ("Chapter 2", 60_000, 70_500),
                ("Chapter 3", 130_500, 169_500)
            ]
        );
        // The same list fits the book merged into one file.
        let merged = place(libby(page, &parts(&[300_000])).unwrap(), 300_000);
        assert_eq!(merged[2].start_ms, 130_500);
        // And not a different book.
        assert!(libby(page, &parts(&[50_000, 50_000, 50_000])).is_none());
    }

    #[test]
    fn libby_toc_without_spine_uses_part_numbers() {
        let page =
            r#"{"toc":[{"title":"A","path":"Part01.mp3"},{"title":"B","path":"Part02.mp3#10"}]}"#;
        let marks = libby(page, &parts(&[100_000, 100_000])).unwrap();
        assert_eq!(marks, [("A".to_owned(), 0), ("B".to_owned(), 110_000)]);
    }

    #[test]
    fn libby_rip_metadata() {
        let json = r#"{"title":"Book","spine":[{"duration":100},{"duration":200}],
            "chapters":[{"title":"One","spine":0,"offset":0},{"title":"Two","spine":1,"offset":15}]}"#;
        let marks = libby_rip(json, &parts(&[100_000, 200_000])).unwrap();
        assert_eq!(marks, [("One".to_owned(), 0), ("Two".to_owned(), 115_000)]);
    }

    #[test]
    fn cue_sheets() {
        let cue = "FILE \"01 Book.mp3\" MP3\n  TRACK 01 AUDIO\n    TITLE \"Opening\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Chapter 1\"\n    INDEX 00 01:29:00\n    INDEX 01 01:30:37\n";
        let marks = cue_sheet(cue, &parts(&[600_000])).unwrap();
        assert_eq!(
            marks,
            [("Opening".to_owned(), 0), ("Chapter 1".to_owned(), 90_493)]
        );
    }

    #[test]
    fn overdrive_markers() {
        let xml = "<Markers><Marker><Name>Chapter 1</Name><Time>0:00.000</Time></Marker><Marker><Name>Tom &amp; Jerry</Name><Time>1:02:03.500</Time></Marker></Markers>";
        assert_eq!(
            media_markers(xml),
            [
                ("Chapter 1".to_owned(), 0),
                ("Tom & Jerry".to_owned(), 3_723_500)
            ]
        );
    }

    #[test]
    fn split_chapters_rejoin() {
        let chapter = |title: &str, start_ms, length_ms| LocalChapter {
            title: title.into(),
            start_ms,
            length_ms,
        };
        let merged = merge(vec![
            chapter("Chapter 5", 0, 10),
            chapter("Chapter 5 (continued)", 10, 5),
            chapter("Chapter 6", 15, 5),
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].length_ms, 15);
    }

    #[test]
    fn damaged_lists_are_ignored_without_panicking() {
        let cue = "FILE \"01 Book.mp3\" MP3\nTRACK 01 AUDIO\nINDEX 01 999999999999999999:00:00\n";
        assert!(cue_sheet(cue, &parts(&[600_000])).is_none());
        let page = r#"{"toc":[{"title":"A","path":"Part01.mp3"},{"title":"B","path":"Part02.mp3#1e300"}]}"#;
        assert_eq!(
            libby(page, &parts(&[100_000, 100_000])).unwrap()[1].1,
            u64::MAX
        );
        // An MP4 box whose 64-bit size runs past the end of the numbers.
        let path = std::env::temp_dir().join(format!("chapters-box-{}.m4b", std::process::id()));
        let mut file = vec![0, 0, 0, 1];
        file.extend(b"free");
        file.extend(u64::MAX.to_be_bytes());
        file.extend([0; 16]);
        std::fs::write(&path, file).unwrap();
        assert!(nero(&path).is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn untitled_and_late_first_chapters() {
        let placed = place(vec![("".into(), 5), ("".into(), 50)], 100);
        assert_eq!(
            (
                placed[0].title.as_str(),
                placed[0].start_ms,
                placed[0].length_ms
            ),
            ("Chapter 1", 0, 50)
        );
        assert_eq!(placed[1].title, "Chapter 2");
    }
}
