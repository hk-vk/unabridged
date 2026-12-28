//! Audiobooks imported from files on this computer (m4b, m4a, mp3, wav, flac…), outside
//! Audible.
//!
//! Each imported book gets an id shaped like an ASIN ("LOCAL" and 15 hex
//! digits from the file's size and first megabyte), so the library, player,
//! bookmarks and read along treat it like any other book. Files stay where
//! they are; the list lives in "Local/books.json" in the app's support
//! folder, apart from any Audible account.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[cfg(any(not(target_os = "macos"), test))]
mod art;
mod chapters;
// Built for tests on macOS too, which play and read the same files.
#[cfg(any(not(target_os = "macos"), test))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) mod pcm;
#[cfg(any(not(target_os = "macos"), test))]
mod reader;

const PREFIX: &str = "LOCAL";
const AUDIO: [&str; 9] = [
    "m4b", "m4a", "mp3", "aac", "mp4", "wav", "flac", "aif", "aiff",
];
/// Books without chapters are split into parts this long, so chapter skips,
/// the chapter sleep timer and read along (which works a chapter at a time)
/// still have something to hold on to.
pub(crate) const PART_MS: u64 = 20 * 60 * 1000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalChapter {
    pub title: String,
    pub start_ms: u64,
    pub length_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioPart {
    pub path: PathBuf,
    pub start_ms: u64,
    pub length_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalBook {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<AudioPart>,
    pub asin: String,
    pub path: PathBuf,
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub narrators: Vec<String>,
    pub duration_ms: u64,
    #[serde(default)]
    pub chapters: Vec<LocalChapter>,
    #[serde(default)]
    pub cover: Option<PathBuf>,
    /// The cover was drawn here, not found; looked up again now and then.
    #[serde(default)]
    pub cover_generated: bool,
    /// When a cover was last looked up online (Unix seconds).
    #[serde(default)]
    pub cover_checked: i64,
    /// Unix seconds.
    pub added: i64,
    #[serde(default)]
    pub finished: bool,
}

/// Where an imported book's chapters came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChapterSource {
    /// The audio files' own chapter tags.
    Files,
    /// The table of contents of a Libby download.
    Libby,
    /// A cue sheet.
    CueSheet,
    /// One chapter for each audio file.
    PerFile,
    /// None: the book is split every 20 minutes until the listener decides.
    Missing,
}

/// A book an import added or refreshed.
#[derive(Clone, Debug)]
pub struct Found {
    pub asin: String,
    pub title: String,
    pub files: usize,
    pub duration_ms: u64,
    pub chapters: usize,
    pub source: ChapterSource,
    /// It was already in the library; the import refreshed it.
    pub known: bool,
}

/// Books one folder was split into, which may be a single book.
#[derive(Clone, Debug)]
pub struct MaybeOne {
    pub folder: String,
    pub asins: Vec<String>,
}

/// Why a file wasn't added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Skip {
    /// An audiobook file that failed to read.
    Damaged,
    /// Audio that can only play in the app it was bought from.
    Protected,
    /// Audio in a format the app can't play, like Ogg.
    Unsupported,
    /// A zip or other archive, maybe holding the book.
    Archive,
    /// An Audible download (.aax), already in the Audible library.
    Audible,
    /// An OverDrive .odm, which only names files to download.
    OverDrive,
    Ebook,
}

impl Skip {
    fn of(path: &Path) -> Option<Skip> {
        let extension = path.extension()?.to_string_lossy().to_lowercase();
        Some(match extension.as_str() {
            "zip" | "rar" | "7z" | "tar" | "gz" => Skip::Archive,
            "aax" | "aaxc" | "aa" => Skip::Audible,
            "odm" => Skip::OverDrive,
            "epub" | "pdf" | "mobi" | "azw" | "azw3" => Skip::Ebook,
            "ogg" | "oga" | "opus" | "wma" | "ape" => Skip::Unsupported,
            "m4p" => Skip::Protected,
            _ => return None,
        })
    }

    /// Worth saying even when other files in the drop were added: these
    /// may be the rest of the book. A stray ebook beside the audio isn't.
    fn always_said(self) -> bool {
        !matches!(self, Skip::Audible | Skip::OverDrive | Skip::Ebook)
    }
}

#[derive(Clone, Debug)]
pub struct Skipped {
    pub name: String,
    pub why: Skip,
}

/// Part of a book, added without the rest of its folder.
#[derive(Clone, Debug)]
pub struct PartOf {
    pub asin: String,
    /// Which file of the folder's set it is, from 1, when it's one file.
    pub part: Option<usize>,
    /// How many files the folder's set has.
    pub of: usize,
    pub folder: PathBuf,
}

/// What an import found.
#[derive(Debug, Default)]
pub struct Imported {
    pub books: Vec<Found>,
    /// Files that weren't added, and why.
    pub skipped: Vec<Skipped>,
    pub maybe_one: Vec<MaybeOne>,
    /// The import took part of a book whose other files sit beside it.
    pub part_of: Option<PartOf>,
}

pub fn is_local(asin: &audible::Asin) -> bool {
    asin.as_str().starts_with(PREFIX)
}

fn directory() -> anyhow::Result<PathBuf> {
    Ok(crate::paths::support()?.join("Local"))
}

fn store_path() -> anyhow::Result<PathBuf> {
    Ok(directory()?.join("books.json"))
}

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The list as last read, with the time and size its file had then.
type Read = (std::time::SystemTime, u64, Arc<Vec<LocalBook>>);
static READ: std::sync::Mutex<Option<Read>> = std::sync::Mutex::new(None);

/// The listener's own books. Every row of a list asks for its book each time it
/// is drawn, so the file is only read again once it has changed.
pub fn books() -> Arc<Vec<LocalBook>> {
    let Ok(path) = store_path() else {
        return Arc::default();
    };
    let Ok((changed, size)) =
        std::fs::metadata(&path).and_then(|file| Ok((file.modified()?, file.len())))
    else {
        return Arc::default();
    };
    let mut read = READ.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((at, length, books)) = read.as_ref()
        && (*at, *length) == (changed, size)
    {
        return books.clone();
    }
    let books: Arc<Vec<LocalBook>> = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    *read = Some((changed, size, books.clone()));
    books
}

fn save(books: &[LocalBook]) -> anyhow::Result<()> {
    let path = store_path()?;
    std::fs::create_dir_all(directory()?)?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&temporary, serde_json::to_vec_pretty(books)?)?;
    std::fs::rename(temporary, path)?;
    // Two saves can land within one tick of the file's clock.
    *READ.lock().unwrap_or_else(|error| error.into_inner()) = None;
    Ok(())
}

fn update<T>(change: impl FnOnce(&mut Vec<LocalBook>) -> T) -> anyhow::Result<T> {
    let _guard = LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("Local library lock failed"))?;
    let mut list = match std::fs::read(store_path()?) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    let result = change(&mut list);
    save(&list)?;
    Ok(result)
}

fn book(asin: &audible::Asin) -> Option<LocalBook> {
    books()
        .iter()
        .find(|book| book.asin == asin.as_str())
        .cloned()
}

/// The book's file, if it is still there.
pub fn file(asin: &audible::Asin) -> Option<PathBuf> {
    let book = book(asin)?;
    (book.path.is_file() && book.parts.iter().all(|part| part.path.is_file())).then_some(book.path)
}

pub fn parts(asin: &audible::Asin) -> Vec<AudioPart> {
    if !is_local(asin) {
        return Vec::new();
    }
    book(asin).map(|book| book.parts).unwrap_or_default()
}

/// The files to join and play as one, or none when the system's player can
/// open the book's one file itself.
pub fn joined(asin: &audible::Asin) -> Vec<AudioPart> {
    if !is_local(asin) {
        return Vec::new();
    }
    let Some(book) = book(asin) else {
        return Vec::new();
    };
    // Windows and many Linux systems can't play AIFF, or keep time in a raw
    // AAC file. macOS plays both.
    let decoded_here = cfg!(not(target_os = "macos"))
        && book.path.extension().is_some_and(|extension| {
            ["aif", "aiff", "aac"]
                .iter()
                .any(|kind| extension.eq_ignore_ascii_case(kind))
        });
    if book.parts.is_empty() && decoded_here {
        vec![AudioPart {
            path: book.path,
            start_ms: 0,
            length_ms: book.duration_ms,
        }]
    } else {
        book.parts
    }
}

pub fn cover(asin: &audible::Asin) -> Option<PathBuf> {
    book(asin)?.cover.filter(|path| path.is_file())
}

pub fn set_finished(asin: &audible::Asin, finished: bool) -> anyhow::Result<()> {
    update(|list| {
        for book in list.iter_mut().filter(|book| book.asin == asin.as_str()) {
            book.finished = finished;
        }
    })
}

/// Forgets the book. Its file is left alone.
pub fn remove(asin: &audible::Asin) -> anyhow::Result<()> {
    let cover = book(asin).and_then(|book| book.cover);
    update(|list| list.retain(|book| book.asin != asin.as_str()))?;
    if let Some(path) = cover {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

pub fn chapter_info(asin: &audible::Asin) -> Option<audible::models::ChapterInfo> {
    let book = book(asin)?;
    serde_json::from_value(serde_json::json!({
        "chapters": book.chapters.iter().map(|chapter| serde_json::json!({
            "title": chapter.title,
            "start_offset_ms": chapter.start_ms,
            "length_ms": chapter.length_ms,
        })).collect::<Vec<_>>(),
        "runtime_length_ms": book.duration_ms,
        "is_accurate": true,
    }))
    .ok()
}

/// The imported books as library items, newest first like Audible's.
pub fn library_items() -> Vec<audible::models::LibraryItem> {
    let mut books = books().to_vec();
    books.sort_by_key(|book| std::cmp::Reverse(book.added));
    books
        .iter()
        .filter_map(|book| {
            let added = chrono::DateTime::from_timestamp(book.added, 0)
                .unwrap_or_default()
                .to_rfc3339();
            serde_json::from_value(serde_json::json!({
                "asin": book.asin,
                "title": book.title,
                "authors": book.authors.iter().map(|name| serde_json::json!({"name": name})).collect::<Vec<_>>(),
                "narrators": book.narrators.iter().map(|name| serde_json::json!({"name": name})).collect::<Vec<_>>(),
                "runtime_length_min": book.duration_ms.div_ceil(60_000),
                "content_type": "Product",
                "content_delivery_type": "SinglePartBook",
                "format_type": "unabridged",
                "product_images": if book.cover.is_some() {
                    serde_json::json!({"500": format!("local:{}", book.asin)})
                } else {
                    serde_json::json!({})
                },
                "purchase_date": added,
                "is_finished": book.finished,
                "status": "Active",
                "origin_type": "Local",
            }))
            .ok()
        })
        .collect()
}

/// Adds the imported books to an Audible library, replacing any copies a
/// saved library already holds. Audible sends its books newest first; these go in by when they were added.
pub fn merge(items: &mut Vec<audible::models::LibraryItem>) {
    merge_newest_first(items, library_items());
}

fn merge_newest_first(
    items: &mut Vec<audible::models::LibraryItem>,
    own: Vec<audible::models::LibraryItem>,
) {
    items.retain(|item| !is_local(&item.asin));
    if !own.is_empty() {
        items.extend(own);
        items.sort_by(|a, b| b.purchase_date.cmp(&a.purchase_date));
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO.contains(&e.to_ascii_lowercase().as_str()))
}

fn collect(path: &Path, out: &mut Vec<PathBuf>, skipped: &mut Vec<Skipped>, depth: usize) {
    if path.is_dir() {
        if depth > 4 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for entry in entries {
            collect(&entry, out, skipped, depth + 1);
        }
    } else if is_audio(path) {
        out.push(path.to_path_buf());
    } else if let Some(why) = Skip::of(path) {
        skipped.push(Skipped {
            name: file_name(path),
            why,
        });
    }
}

fn identify(path: &Path) -> anyhow::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    let mut head = vec![0; 1024 * 1024];
    let mut read = 0;
    while read < head.len() {
        let n = file.read(&mut head[read..])?;
        if n == 0 {
            break;
        }
        read += n;
    }
    head.truncate(read);
    let mut hash = Sha256::new();
    hash.update(length.to_le_bytes());
    hash.update(&head);
    Ok(format!("{PREFIX}{}", &hex::encode(hash.finalize())[..15]).to_uppercase())
}

/// Books put together from audio files, each with where its chapters came
/// from.
/// A book the import put together, before it's saved.
struct ReadBook {
    book: LocalBook,
    source: ChapterSource,
    /// Its files carry an album tag, so the import already knows which
    /// book they belong to.
    tagged: bool,
}

type Grouped = Vec<ReadBook>;

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Reads every audio file in `paths` (folders are searched) and groups the
/// tracks into books, without saving anything. With `one_book`, they all
/// become one book. Also returns the files it couldn't use, the audio files
/// it read. Blocking.
fn read(
    paths: &[PathBuf],
    one_book: bool,
) -> anyhow::Result<(Grouped, Vec<Skipped>, Vec<PathBuf>)> {
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    for path in paths {
        collect(path, &mut files, &mut skipped, 0);
    }
    files.sort();
    files.dedup();
    // Reading a file is mostly waiting on the disk, so read several at once.
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8);
    let chunk = files.len().div_ceil(workers).max(1);
    let read: Vec<(PathBuf, anyhow::Result<Track>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(chunk)
            .map(|paths| {
                let handle = scope.spawn(move || {
                    paths
                        .iter()
                        .map(|p| (p.clone(), read_track(p)))
                        .collect::<Vec<_>>()
                });
                (paths, handle)
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|(paths, handle)| {
                // A file that crashed the reader is listed as unreadable,
                // with the others it was read alongside, not dropped.
                handle.join().unwrap_or_else(|_| {
                    paths
                        .iter()
                        .map(|p| (p.clone(), Err(anyhow::anyhow!("The reader stopped"))))
                        .collect()
                })
            })
            .collect()
    });
    let mut tracks = Vec::new();
    for (path, outcome) in read {
        match outcome {
            Ok(track) => tracks.push(track),
            Err(_) => skipped.push(Skipped {
                name: file_name(&path),
                why: if protected(&path) {
                    Skip::Protected
                } else {
                    Skip::Damaged
                },
            }),
        }
    }
    let mut books = group_tracks(tracks, one_book)?;
    for ReadBook { book, source, .. } in &mut books {
        if let Some((listed, kind)) = chapters::beside(book) {
            book.chapters = listed;
            *source = kind;
        }
    }
    Ok((books, skipped, files))
}

/// Adds every audio file in `paths` (folders are searched) to the library.
/// Blocking.
pub fn import(paths: Vec<PathBuf>) -> anyhow::Result<Imported> {
    let (books, mut skipped, files) = read(&paths, false)?;
    if !books.is_empty() {
        skipped.retain(|file| file.why.always_said());
    }
    let maybe_one = maybe_one(&books);
    let part_of = books
        .iter()
        .find_map(|read| part_of(&read.book, read.source, &files));
    let books = update(|list| {
        books
            .into_iter()
            .map(|read| store(list, read.book, read.source))
            .collect()
    })?;
    Ok(Imported {
        books,
        skipped,
        maybe_one,
        part_of,
    })
}

/// Adds a book to the saved list, or refreshes the copy already there.
fn store(list: &mut Vec<LocalBook>, book: LocalBook, source: ChapterSource) -> Found {
    let mut found = Found {
        asin: book.asin.clone(),
        title: book.title.clone(),
        files: book.parts.len().max(1),
        duration_ms: book.duration_ms,
        chapters: book.chapters.len(),
        source,
        known: false,
    };
    if let Some(existing) = list.iter_mut().find(|b| b.asin == book.asin) {
        // Same audio, maybe moved: follow it.
        existing.path = book.path;
        existing.parts = book.parts;
        existing.chapters = book.chapters;
        existing.duration_ms = book.duration_ms;
        found.known = true;
    } else {
        list.push(book);
    }
    found
}

/// Books from one folder that may be one book cut up: none has chapters of
/// its own, which separate books usually do.
fn maybe_one(books: &[ReadBook]) -> Vec<MaybeOne> {
    let mut folders: std::collections::BTreeMap<&Path, Vec<String>> = Default::default();
    for ReadBook {
        book,
        source,
        tagged,
    } in books
    {
        // Album tags that differ already say these are separate books.
        if *tagged || !matches!(source, ChapterSource::PerFile | ChapterSource::Missing) {
            continue;
        }
        // A book's path is its first file's.
        folders
            .entry(disc_folder(&book.path))
            .or_default()
            .push(book.asin.clone());
    }
    folders
        .into_iter()
        .filter(|(_, asins)| asins.len() > 1)
        .map(|(folder, asins)| MaybeOne {
            folder: folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            asins,
        })
        .collect()
}

/// A book without chapters of its own made from some of a numbered set of
/// files, like Part03.mp3 of Part01 to Part29, when the import didn't take
/// the rest.
fn part_of(book: &LocalBook, source: ChapterSource, imported: &[PathBuf]) -> Option<PartOf> {
    if !matches!(source, ChapterSource::Missing | ChapterSource::PerFile) {
        return None;
    }
    let files: Vec<&Path> = if book.parts.is_empty() {
        vec![book.path.as_path()]
    } else {
        book.parts.iter().map(|part| part.path.as_path()).collect()
    };
    let series =
        |path: &Path| chapter_series(&path.file_stem().unwrap_or_default().to_string_lossy());
    let key = series(files[0])?;
    let folder = disc_folder(files[0]);
    let mut set = Vec::new();
    collect(folder, &mut set, &mut Vec::new(), 1);
    // Only this folder and its disc folders, the way an import groups
    // them, so other folders' numbered files don't count.
    set.retain(|path| disc_folder(path) == folder && series(path).as_ref() == Some(&key));
    set.sort_by_cached_key(|path| natural_key(&path.to_string_lossy()));
    if set.len() <= files.len() || set.iter().all(|path| imported.contains(path)) {
        return None;
    }
    Some(PartOf {
        asin: book.asin.clone(),
        part: (files.len() == 1)
            .then(|| set.iter().position(|path| path == files[0]).map(|i| i + 1))
            .flatten(),
        of: set.len(),
        folder: folder.to_path_buf(),
    })
}

/// Adds the folder a part came from, and forgets the books made from some
/// of its files before.
pub fn add_folder(part: &PartOf) -> anyhow::Result<Imported> {
    let found = import(vec![part.folder.clone()])?;
    let files = |book: &LocalBook| -> Vec<PathBuf> {
        if book.parts.is_empty() {
            vec![book.path.clone()]
        } else {
            book.parts.iter().map(|part| part.path.clone()).collect()
        }
    };
    let library = books();
    let (added, older): (Vec<_>, Vec<_>) = library
        .iter()
        .partition(|book| found.books.iter().any(|f| f.asin == book.asin));
    let covered: std::collections::HashSet<PathBuf> = added.iter().flat_map(|b| files(b)).collect();
    for book in older {
        if files(book).iter().all(|path| covered.contains(path)) {
            remove(&audible::Asin::new(book.asin.clone())?)?;
        }
    }
    Ok(found)
}

/// Splits a book without chapters every 20 minutes, or makes it one
/// chapter.
pub fn set_split(asin: &str, split: bool) -> anyhow::Result<()> {
    let found = update(|list| {
        let Some(book) = list.iter_mut().find(|book| book.asin == asin) else {
            return false;
        };
        book.chapters = if split {
            even_parts(book.duration_ms)
        } else {
            vec![LocalChapter {
                title: book.title.clone(),
                start_ms: 0,
                length_ms: book.duration_ms,
            }]
        };
        true
    })?;
    anyhow::ensure!(found, "The book is no longer in your library");
    Ok(())
}

/// Joins books into one, in file order, and forgets the separate books.
/// Their files stay where they are.
pub fn combine(asins: &[String]) -> anyhow::Result<Found> {
    let paths: Vec<PathBuf> = books()
        .to_vec()
        .into_iter()
        .filter(|book| asins.contains(&book.asin))
        .flat_map(|book| {
            if book.parts.is_empty() {
                vec![book.path]
            } else {
                book.parts.into_iter().map(|part| part.path).collect()
            }
        })
        .collect();
    // Check every file reads before saving, so a failure leaves the
    // separate books as they were.
    let (books, skipped, _) = read(&paths, true)?;
    anyhow::ensure!(
        skipped.is_empty(),
        "Couldn’t read {}",
        skipped
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let [ReadBook { book, source, .. }]: [_; 1] = books
        .try_into()
        .map_err(|_| anyhow::anyhow!("These books have no audio left to combine"))?;
    let (joined, covers) = update(|list| {
        let mut covers = Vec::new();
        list.retain(|old| {
            let gone = old.asin != book.asin && asins.contains(&old.asin);
            if gone {
                covers.extend(old.cover.clone());
            }
            !gone
        });
        (store(list, book, source), covers)
    })?;
    for cover in covers {
        let _ = std::fs::remove_file(cover);
    }
    Ok(joined)
}

#[derive(Deserialize)]
struct Metadata {
    track: u32,
    disc: u32,
    title: Option<String>,
    album: Option<String>,
    author: Option<String>,
    narrator: Option<String>,
    duration: f64,
    #[serde(default)]
    chapters: Vec<MetadataChapter>,
    /// OverDrive's MediaMarkers XML, when the file has it.
    #[serde(default)]
    markers: Option<String>,
    #[serde(default)]
    cover: bool,
}

#[derive(Deserialize)]
struct MetadataChapter {
    title: String,
    start: f64,
    duration: f64,
}

#[cfg(target_os = "macos")]
fn metadata(path: &Path, cover: &Path) -> anyhow::Result<Metadata> {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn ba_local_metadata(path: *const c_char, cover: *const c_char) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }
    let path = CString::new(path.as_os_str().as_bytes())?;
    let cover = CString::new(cover.as_os_str().as_bytes())?;
    // SAFETY: both are valid C strings; the result is malloc'd JSON or null.
    let raw = unsafe { ba_local_metadata(path.as_ptr(), cover.as_ptr()) };
    anyhow::ensure!(!raw.is_null(), "Could not read the file");
    // SAFETY: raw is a NUL-terminated string from ba_local_metadata.
    let json = unsafe { CStr::from_ptr(raw) }.to_bytes().to_vec();
    // SAFETY: allocated with malloc on the Objective-C side.
    unsafe { free(raw.cast()) };
    Ok(serde_json::from_slice(&json)?)
}

#[cfg(not(target_os = "macos"))]
use reader::metadata;

/// Whether a file that failed to read is copy-protected rather than damaged.
#[cfg(target_os = "macos")]
fn protected(path: &Path) -> bool {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn ba_local_protected(path: *const c_char) -> i32;
    }
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: path is a valid C string for the call's duration.
    unsafe { ba_local_protected(path.as_ptr()) == 1 }
}

#[cfg(not(target_os = "macos"))]
use chapters::protected;

fn split_names(text: Option<String>) -> Vec<String> {
    text.map(|text| {
        text.split([';', '/', '&'])
            .flat_map(|part| part.split(", "))
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(String::from)
            .collect()
    })
    .unwrap_or_default()
}

struct Track {
    book: LocalBook,
    album: String,
    disc: u32,
    number: u32,
    chapter: String,
    /// The chapters the file itself names (tags, CHAP frames, markers).
    own: Vec<LocalChapter>,
}

fn read_track(path: &Path) -> anyhow::Result<Track> {
    let asin = identify(path)?;
    let covers = directory()?.join("Covers");
    std::fs::create_dir_all(&covers)?;
    let cover = covers.join(format!("{asin}.image"));
    let meta = metadata(path, &cover)?;
    if meta.cover && !is_square(&cover) {
        // Left as it was if it can't be redrawn.
        square_cover(&cover, &cover);
    }
    let duration_ms = (meta.duration.max(0.) * 1000.) as u64;
    anyhow::ensure!(duration_ms > 0, "No audio found");
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into());
    let album = meta.album.unwrap_or_default().trim().to_owned();
    let tagged = meta
        .title
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let title = tagged.clone().unwrap_or_else(|| {
        if album.is_empty() {
            stem.clone()
        } else {
            album.clone()
        }
    });
    let chapter = tagged.filter(|s| s != &album).unwrap_or(stem);
    let mut own: Vec<LocalChapter> = meta
        .chapters
        .iter()
        .map(|c| LocalChapter {
            title: c.title.trim().to_string(),
            start_ms: (c.start.max(0.) * 1000.) as u64,
            length_ms: (c.duration.max(0.) * 1000.) as u64,
        })
        .filter(|c| c.length_ms > 0)
        .collect();
    if own.iter().all(|c| c.title.is_empty()) {
        let tagged = chapters::in_file(path, meta.markers.as_deref());
        if own.is_empty() || tagged.iter().any(|(title, _)| !title.is_empty()) {
            own = chapters::place(tagged, duration_ms);
        }
    }
    let chapters = if own.len() > 1 {
        own.clone()
    } else {
        even_parts(duration_ms)
    };
    Ok(Track {
        album,
        chapter,
        disc: meta.disc,
        number: meta.track,
        own,
        book: LocalBook {
            parts: Vec::new(),
            asin,
            path: path.to_path_buf(),
            title,
            authors: split_names(meta.author),
            narrators: split_names(meta.narrator),
            duration_ms,
            chapters,
            cover: meta.cover.then_some(cover),
            cover_generated: false,
            cover_checked: 0,
            added: chrono::Utc::now().timestamp(),
            finished: false,
        },
    })
}

fn even_parts(duration_ms: u64) -> Vec<LocalChapter> {
    (0..duration_ms.div_ceil(PART_MS))
        .map(|n| LocalChapter {
            title: format!("Part {}", n + 1),
            start_ms: n * PART_MS,
            length_ms: PART_MS.min(duration_ms - n * PART_MS),
        })
        .collect()
}

// Compare complete digit runs, so "Chapter 10" follows "Chapter 2".
#[derive(Ord, PartialOrd, Eq, PartialEq)]
enum NamePart {
    Number(u64),
    Text(String),
}

fn natural_key(name: &str) -> Vec<NamePart> {
    let mut key = Vec::new();
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let chunk = &rest[..end];
        key.push(match chunk.parse() {
            Ok(n) => NamePart::Number(n),
            Err(_) => NamePart::Text(chunk.to_lowercase()),
        });
        rest = &rest[end..];
    }
    key
}

fn folder(track: &Track) -> &Path {
    disc_folder(&track.book.path)
}

/// The folder a book's file is in, counting "Disc 2" folders as their parent.
fn disc_folder(path: &Path) -> &Path {
    let parent = path.parent().unwrap_or(Path::new(""));
    let name = parent
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if ["cd", "disc", "disk"].iter().any(|prefix| {
        name.strip_prefix(prefix)
            .is_some_and(|number| number.trim().parse::<u32>().is_ok())
    }) {
        return parent.parent().unwrap_or(parent);
    }
    parent
}

// Keep "Dune - Chapter 1" separate from "Emma - Chapter 1" even
// when both are dropped from the same folder without album tags.
fn chapter_series(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    for label in ["chapter", "track", "part", "ch"] {
        if let Some((prefix, suffix)) = lower.rsplit_once(label)
            && !prefix.ends_with(char::is_alphanumeric)
            && suffix
                .trim_start_matches([' ', '-', '_', '.'])
                .starts_with(|c: char| c.is_ascii_digit())
        {
            return Some(prefix.trim_end_matches([' ', '-', '_', '.']).to_owned());
        }
    }
    let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
    (1..=3).contains(&digits).then(String::new)
}

fn group_tracks(tracks: Vec<Track>, one_book: bool) -> anyhow::Result<Grouped> {
    let alone = |track: Track| {
        let source = if track.own.len() > 1 {
            ChapterSource::Files
        } else {
            ChapterSource::Missing
        };
        ReadBook {
            tagged: !track.album.is_empty(),
            book: track.book,
            source,
        }
    };
    let mut groups = std::collections::BTreeMap::new();
    let mut books = Vec::new();
    for track in tracks {
        let key = if one_book {
            (PathBuf::new(), String::new())
        } else {
            let name = track
                .book
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let series = chapter_series(&name);
            // A file with chapters of its own is a whole book unless its
            // album tag ties it to others, like an m4b split in two.
            if track.album.is_empty()
                && (track.own.len() > 1 || (track.number == 0 && series.is_none()))
            {
                books.push(alone(track));
                continue;
            }
            let group = if track.album.is_empty() {
                format!("series:{}", series.unwrap_or_default())
            } else {
                format!("album:{}", track.album.to_lowercase())
            };
            (folder(&track).to_owned(), group)
        };
        groups.entry(key).or_insert_with(Vec::new).push(track);
    }
    for group in groups.into_values() {
        let standalone = !one_book
            && group.iter().all(|track| {
                track.number == 1
                    && track.disc <= 1
                    && track.album.is_empty()
                    && chapter_series(
                        &track
                            .book
                            .path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy(),
                    )
                    .is_none()
            });
        if group.len() == 1 || standalone {
            books.extend(group.into_iter().map(alone));
        } else {
            let source = if group.iter().any(|track| track.own.len() > 1) {
                ChapterSource::Files
            } else {
                ChapterSource::PerFile
            };
            let tagged = !group[0].album.is_empty();
            books.push(ReadBook {
                book: assemble(group)?,
                source,
                tagged,
            });
        }
    }
    Ok(books)
}

fn assemble(mut tracks: Vec<Track>) -> anyhow::Result<LocalBook> {
    use sha2::{Digest, Sha256};
    // Incomplete numbering is less reliable than the filenames.
    let numbered = tracks.iter().all(|t| t.number > 0)
        && tracks
            .iter()
            .map(|t| (t.disc, t.number))
            .collect::<std::collections::HashSet<_>>()
            .len()
            == tracks.len();
    tracks.sort_by_cached_key(|t| {
        (
            t.disc,
            if numbered { t.number } else { 0 },
            natural_key(&t.book.path.to_string_lossy()),
        )
    });
    let first = &tracks[0];
    let mut book = first.book.clone();
    book.title = if !first.album.is_empty()
        && tracks
            .iter()
            .all(|t| t.album.eq_ignore_ascii_case(&first.album))
    {
        first.album.clone()
    } else {
        folder(first)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| first.chapter.clone())
    };
    book.chapters.clear();
    book.duration_ms = 0;
    let mut hash = Sha256::new();
    for track in &tracks {
        hash.update(track.book.asin.as_bytes());
        let start_ms = book.duration_ms;
        let length_ms = track.book.duration_ms;
        book.parts.push(AudioPart {
            path: track.book.path.clone(),
            start_ms,
            length_ms,
        });
        if track.own.len() > 1 {
            for mut chapter in track.own.clone() {
                chapter.start_ms += start_ms;
                book.chapters.push(chapter);
            }
        } else {
            let named = track
                .own
                .first()
                .map(|c| c.title.trim())
                .filter(|t| !t.is_empty());
            let title = named.map_or_else(
                || chapters::tidy(&track.chapter, &track.album, &track.book.authors),
                str::to_owned,
            );
            book.chapters.push(LocalChapter {
                title: if title.is_empty() {
                    format!("Part {}", book.chapters.len() + 1)
                } else {
                    title
                },
                start_ms,
                length_ms,
            });
        }
        book.duration_ms += length_ms;
    }
    book.chapters = chapters::merge(std::mem::take(&mut book.chapters));
    book.asin = format!("{PREFIX}{}", &hex::encode(hash.finalize())[..15]).to_uppercase();
    // Own the artwork independently of any previously imported single track.
    if let Some(source) = tracks.iter().find_map(|t| t.book.cover.as_ref()) {
        let target = directory()?
            .join("Covers")
            .join(format!("{}.image", book.asin));
        std::fs::copy(source, &target)?;
        book.cover = Some(target);
    }
    Ok(book)
}

// ---- Covers for books that came without one -------------------------------

/// Books with a drawn cover are looked up online again after this long.
const RECHECK_SECONDS: i64 = 7 * 24 * 60 * 60;
static FILLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn wants_cover(book: &LocalBook, now: i64) -> bool {
    let missing = !book.cover.as_ref().is_some_and(|path| path.is_file());
    missing || (book.cover_generated && now - book.cover_checked > RECHECK_SECONDS)
}

/// Claims the cover fill, so only one runs at a time.
pub fn begin_cover_fill() -> bool {
    !FILLING.swap(true, std::sync::atomic::Ordering::SeqCst)
}

/// Finds a cover online (Open Library, then Google Books) for each book
/// without one, or draws one. Blocking. Returns whether any cover changed.
/// Call after [begin_cover_fill] returned true.
pub fn fill_covers() -> bool {
    let changed = fill_covers_inner().unwrap_or(false);
    FILLING.store(false, std::sync::atomic::Ordering::SeqCst);
    changed
}

/// Whether a cover fills a square frame, or isn't an image to measure.
fn is_square(cover: &Path) -> bool {
    image::ImageReader::open(cover)
        .and_then(|reader| reader.with_guessed_format())
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_none_or(|(width, height)| width.abs_diff(height) <= width.max(height) / 100)
}

/// Squares the covers of books added before imports did. Returns whether
/// there were any.
fn square_old_covers(now: i64) -> anyhow::Result<bool> {
    let covers = directory()?.join("Covers");
    let mut squared = Vec::new();
    for book in books().to_vec() {
        let Some(old) = book.cover.filter(|path| path.is_file() && !is_square(path)) else {
            continue;
        };
        // A new file name, so a cover already on screen reloads.
        let new = covers.join(format!("{}-square-{now}.image", book.asin));
        if square_cover(&old, &new) {
            squared.push((book.asin, old, new));
        }
    }
    if squared.is_empty() {
        return Ok(false);
    }
    update(|list| {
        for (asin, old, new) in &squared {
            if let Some(book) = list.iter_mut().find(|book| book.asin == *asin) {
                book.cover = Some(new.clone());
                let _ = std::fs::remove_file(old);
            }
        }
    })?;
    Ok(true)
}

fn fill_covers_inner() -> anyhow::Result<bool> {
    let now = chrono::Utc::now().timestamp();
    let squared = square_old_covers(now)?;
    let wanted: Vec<LocalBook> = books()
        .to_vec()
        .into_iter()
        .filter(|b| wants_cover(b, now))
        .collect();
    if wanted.is_empty() {
        return Ok(squared);
    }
    let covers = directory()?.join("Covers");
    std::fs::create_dir_all(&covers)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("Unabridged (audiobook player)")
        .build()?;
    let mut results = Vec::new();
    for book in wanted {
        let author = book.authors.first().cloned().unwrap_or_default();
        // A new file name each time, so a cover already on screen reloads.
        let found = covers.join(format!("{}-{now}.image", book.asin));
        let online = rt
            .block_on(find_cover(&client, &book.title, &author))
            .ok()
            .flatten()
            .and_then(|bytes| {
                let raw = covers.join(format!("{}-{now}.download", book.asin));
                std::fs::write(&raw, bytes).ok()?;
                let ok = square_cover(&raw, &found);
                let _ = std::fs::remove_file(&raw);
                ok.then_some(found.clone())
            });
        let (cover, generated) = match online {
            Some(path) => (Some(path), false),
            None if book.cover.as_ref().is_some_and(|p| p.is_file()) => {
                (book.cover.clone(), book.cover_generated)
            }
            None => {
                let drawn = covers.join(format!("{}-drawn.image", book.asin));
                let ok = generate_cover(&book.title, &author, seed(&book.title), &drawn);
                (ok.then_some(drawn), true)
            }
        };
        if let (Some(old), Some(new)) = (&book.cover, &cover)
            && old != new
        {
            let _ = std::fs::remove_file(old);
        }
        results.push((book.asin, cover, generated));
    }
    update(|list| {
        let mut changed = squared;
        for (asin, cover, generated) in results {
            if let Some(book) = list.iter_mut().find(|b| b.asin == asin) {
                changed |= book.cover != cover;
                book.cover = cover;
                book.cover_generated = generated;
                book.cover_checked = now;
            }
        }
        changed
    })
}

fn seed(title: &str) -> u64 {
    // FNV-1a, so a title always draws the same cover.
    title
        .to_lowercase()
        .bytes()
        .fold(0xcbf29ce484222325, |hash, byte| {
            (hash ^ byte as u64).wrapping_mul(0x100000001b3)
        })
}

/// The words of a title, without edition notes like "(Unabridged)".
pub(crate) fn title_words(title: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut depth = 0;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let plain = plain.split([':', '|']).next().unwrap_or_default();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| !w.is_empty() && !["unabridged", "abridged", "audiobook"].contains(&w.as_str()))
        .collect()
}

/// Whether a search result's title is this book's: the same words, allowing
/// for a subtitle on either side.
pub(crate) fn same_title(ours: &[String], theirs: &str) -> bool {
    let theirs = title_words(theirs);
    !ours.is_empty() && theirs.starts_with(ours)
}

async fn get(client: &reqwest::Client, url: reqwest::Url) -> anyhow::Result<Vec<u8>> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    const LIMIT: usize = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(bytes.len() + chunk.len() <= LIMIT, "Too large");
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Cover art worth showing: decodes, and is not a thumbnail or placeholder.
fn usable(bytes: &[u8]) -> bool {
    image::load_from_memory(bytes).is_ok_and(|image| image.width() >= 180 && image.height() >= 180)
}

async fn find_cover(
    client: &reqwest::Client,
    title: &str,
    author: &str,
) -> anyhow::Result<Option<Vec<u8>>> {
    let words = title_words(title);
    if words.is_empty() {
        return Ok(None);
    }
    let query = words.join(" ");
    if let Ok(Some(bytes)) = open_library(client, &words, &query, author).await {
        return Ok(Some(bytes));
    }
    google_books(client, &words, &query, author).await
}

async fn open_library(
    client: &reqwest::Client,
    words: &[String],
    query: &str,
    author: &str,
) -> anyhow::Result<Option<Vec<u8>>> {
    let mut url = reqwest::Url::parse("https://openlibrary.org/search.json")?;
    url.query_pairs_mut()
        .append_pair("title", query)
        .append_pair("limit", "8")
        .append_pair("fields", "title,cover_i");
    if !author.is_empty() {
        url.query_pairs_mut().append_pair("author", author);
    }
    let found: serde_json::Value = serde_json::from_slice(&get(client, url).await?)?;
    let docs = found["docs"].as_array().cloned().unwrap_or_default();
    for doc in docs {
        let (Some(their_title), Some(id)) = (doc["title"].as_str(), doc["cover_i"].as_i64()) else {
            continue;
        };
        if !same_title(words, their_title) {
            continue;
        }
        let url = reqwest::Url::parse(&format!(
            "https://covers.openlibrary.org/b/id/{id}-L.jpg?default=false"
        ))?;
        if let Ok(bytes) = get(client, url).await
            && usable(&bytes)
        {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

async fn google_books(
    client: &reqwest::Client,
    words: &[String],
    query: &str,
    author: &str,
) -> anyhow::Result<Option<Vec<u8>>> {
    let mut q = format!("intitle:{query}");
    if !author.is_empty() {
        q.push_str(&format!(" inauthor:{author}"));
    }
    let mut url = reqwest::Url::parse("https://www.googleapis.com/books/v1/volumes")?;
    url.query_pairs_mut()
        .append_pair("q", &q)
        .append_pair("maxResults", "8")
        .append_pair("printType", "books");
    let found: serde_json::Value = serde_json::from_slice(&get(client, url).await?)?;
    let items = found["items"].as_array().cloned().unwrap_or_default();
    for item in items {
        let info = &item["volumeInfo"];
        let Some(their_title) = info["title"].as_str() else {
            continue;
        };
        let Some(link) = info["imageLinks"]["thumbnail"]
            .as_str()
            .or(info["imageLinks"]["smallThumbnail"].as_str())
        else {
            continue;
        };
        if !same_title(words, their_title) {
            continue;
        }
        // Ask for a larger rendition than the thumbnail, without the page curl.
        let link = link
            .replacen("http://", "https://", 1)
            .replace("&edge=curl", "")
            + "&fife=w800";
        let Ok(url) = reqwest::Url::parse(&link) else {
            continue;
        };
        if let Ok(bytes) = get(client, url).await
            && usable(&bytes)
        {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

#[cfg(target_os = "macos")]
fn square_cover(from: &Path, to: &Path) -> bool {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn ba_local_square_cover(input: *const c_char, output: *const c_char) -> i32;
    }
    let (Ok(from), Ok(to)) = (
        CString::new(from.as_os_str().as_bytes()),
        CString::new(to.as_os_str().as_bytes()),
    ) else {
        return false;
    };
    // SAFETY: both are valid C strings for the call's duration.
    unsafe { ba_local_square_cover(from.as_ptr(), to.as_ptr()) == 1 }
}

#[cfg(not(target_os = "macos"))]
use art::square as square_cover;

#[cfg(target_os = "macos")]
fn generate_cover(title: &str, author: &str, seed: u64, to: &Path) -> bool {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn ba_local_generate_cover(
            title: *const c_char,
            author: *const c_char,
            seed: u64,
            output: *const c_char,
        ) -> i32;
    }
    let clean = |s: &str| CString::new(s.replace('\0', "")).unwrap_or_default();
    let (title, author) = (clean(title), clean(author));
    let Ok(to) = CString::new(to.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: all are valid C strings for the call's duration.
    unsafe { ba_local_generate_cover(title.as_ptr(), author.as_ptr(), seed, to.as_ptr()) == 1 }
}

#[cfg(not(target_os = "macos"))]
use art::draw as generate_cover;

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/local/fixtures")
            .join(name)
    }

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("local-{}-{name}", std::process::id()))
    }

    /// The reader Windows and Linux use, on files with everything in them.
    #[test]
    fn tags_chapters_and_covers_are_read_without_apple() {
        for name in ["chapters.m4b", "chapters.mp3"] {
            let cover = scratch(name);
            let meta = reader::metadata(&fixture(name), &cover).unwrap();
            assert_eq!(meta.title.as_deref(), Some("The Small Book"), "{name}");
            assert_eq!(meta.album.as_deref(), Some("The Small Book"), "{name}");
            assert_eq!(meta.author.as_deref(), Some("Ada Writer"), "{name}");
            assert_eq!(meta.narrator.as_deref(), Some("Nora Reader"), "{name}");
            assert_eq!((meta.track, meta.disc), (2, 1), "{name}");
            assert!(
                (meta.duration - 6.).abs() < 0.1,
                "{name}: {}",
                meta.duration
            );
            assert!(meta.cover, "{name}");
            let art = image::load_from_memory(&std::fs::read(&cover).unwrap()).unwrap();
            assert_eq!((art.width(), art.height()), (200, 300), "{name}");
            std::fs::remove_file(cover).unwrap();
            let marks = chapters::in_file(&fixture(name), None);
            let expected = [("Opening", 0), ("Café, Part Two", 2000), ("The End", 4500)];
            assert_eq!(
                marks,
                expected.map(|(title, start)| (title.to_owned(), start)),
                "{name}"
            );
        }
        // Raw AAC has no length anywhere, so its audio is counted.
        let raw = reader::metadata(&fixture("raw.aac"), &scratch("none")).unwrap();
        assert!((raw.duration - 3.).abs() < 0.1, "{}", raw.duration);
        assert!(!raw.cover);
        assert!(reader::metadata(&fixture("mod.rs"), &scratch("none")).is_err());
    }

    /// An MP3 made by joining others keeps the first one's header, which
    /// gives only that one's length.
    #[test]
    fn a_joined_mp3_is_as_long_as_its_audio() {
        let path = scratch("joined.mp3");
        let mut bytes = std::fs::read(fixture("one.mp3")).unwrap();
        bytes.extend(std::fs::read(fixture("two.mp3")).unwrap());
        std::fs::write(&path, bytes).unwrap();
        let meta = reader::metadata(&path, &scratch("none")).unwrap();
        assert!((meta.duration - 5.).abs() < 0.2, "{}", meta.duration);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn copy_protected_audio_is_told_from_damaged() {
        assert!(!chapters::protected(&fixture("chapters.m4b")));
        assert!(!chapters::protected(&fixture("one.mp3")));
        let mut bytes = std::fs::read(fixture("chapters.m4b")).unwrap();
        let entry = bytes.windows(4).position(|w| w == b"mp4a").unwrap();
        bytes[entry..entry + 4].copy_from_slice(b"drms");
        let path = scratch("protected.m4b");
        std::fs::write(&path, bytes).unwrap();
        assert!(chapters::protected(&path));
        std::fs::remove_file(path).unwrap();
    }

    /// A 440 Hz file and an 880 Hz one play as one book: the pitch changes
    /// exactly where the second starts, with no quiet between.
    #[test]
    fn split_files_decode_as_one_book_without_a_gap() {
        let part = |name: &str, start_ms, length_ms| AudioPart {
            path: fixture(name),
            start_ms,
            length_ms,
        };
        let parts = [part("one.mp3", 0, 2000), part("two.mp3", 2000, 3000)];
        let mut book = pcm::Pcm::open(&parts).unwrap();
        assert_eq!((book.rate(), book.channels()), (22_050, 1));
        assert_eq!(book.duration(), 5.);
        let mut all = Vec::new();
        loop {
            let samples = book.read(1000).unwrap();
            if samples.is_empty() {
                break;
            }
            all.extend(samples);
        }
        assert_eq!(all.len(), 5 * 22_050);
        let rises =
            |samples: &[i16]| samples.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as i32;
        let tenth = |from: f64| &all[(from * 22_050.) as usize..][..2205];
        assert!((rises(tenth(1.85)) - 44).abs() <= 1);
        assert!((rises(tenth(2.05)) - 88).abs() <= 1);
        // Never quiet for longer than a few milliseconds around the join.
        let join = &all[(1.95 * 22_050.) as usize..(2.05 * 22_050.) as usize];
        let loud = join.chunks(110).filter(|c| c.iter().any(|s| s.abs() > 500));
        assert!(loud.count() >= join.chunks(110).count() - 2);

        // A seek lands on the same sound as playing through to it.
        for at in [0.1, 0.7, 1.99, 2.1, 4.9] {
            book.seek(at);
            let frame = (at * 22_050.).round() as usize;
            let found = book.read(1000).unwrap();
            let off = found.iter().zip(&all[frame..]).map(|(a, b)| (a - b).abs());
            assert!(off.max().unwrap() < 10, "{at}");
        }
        book.seek(99.);
        assert!(book.read(1000).unwrap().is_empty());
    }

    /// Files recorded differently still play at the right pitch and length.
    #[test]
    fn a_split_book_can_mix_recordings() {
        // A second of 440 Hz, 44.1 kHz stereo, as AIFF.
        let samples = (0..44_100).flat_map(|i| {
            let sample = (f64::from(i) * 440. * std::f64::consts::TAU / 44_100.).sin() * 4000.;
            [sample as i16; 2]
        });
        let sound: Vec<u8> = samples.flat_map(i16::to_be_bytes).collect();
        let mut form = b"AIFFCOMM".to_vec();
        form.extend(18u32.to_be_bytes());
        form.extend([0, 2, 0, 0, 0xac, 0x44, 0, 16]);
        // 44,100 as an 80-bit float.
        form.extend([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]);
        form.extend(b"SSND");
        form.extend((sound.len() as u32 + 8).to_be_bytes());
        form.extend([0; 8]);
        form.extend(sound);
        let path = scratch("tone.aiff");
        let length = (form.len() as u32).to_be_bytes();
        std::fs::write(&path, [&b"FORM"[..], &length, &form].concat()).unwrap();
        let meta = reader::metadata(&path, &scratch("none")).unwrap();
        assert!((meta.duration - 1.).abs() < 0.001, "{}", meta.duration);

        let part = |path: PathBuf, start_ms, length_ms| AudioPart {
            path,
            start_ms,
            length_ms,
        };
        let parts = [
            part(fixture("one.mp3"), 0, 2000),
            part(path.clone(), 2000, 1000),
        ];
        let mut book = pcm::Pcm::open(&parts).unwrap();
        book.seek(2.);
        let mut samples = Vec::new();
        while samples.len() < 22_050 {
            samples.extend(book.read(4000).unwrap());
        }
        assert_eq!(samples.len(), 22_050);
        assert!(book.read(1).unwrap().is_empty());
        let rises = samples.windows(2).filter(|w| w[0] < 0 && w[1] >= 0);
        assert!((439..=440).contains(&rises.count()));
        std::fs::remove_file(path).unwrap();
    }

    /// Set COVERS to a folder to look at what they draw.
    #[test]
    fn covers_are_made_square_without_apple() {
        let folder = std::env::var_os("COVERS").map(PathBuf::from);
        let place = |name: &str| match &folder {
            Some(folder) => folder.join(name),
            None => scratch(name),
        };
        let check = |path: PathBuf| {
            let image = image::load_from_memory(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!((image.width(), image.height()), (1200, 1200));
            if folder.is_none() {
                std::fs::remove_file(path).unwrap();
            }
        };
        let art = scratch("art");
        reader::metadata(&fixture("chapters.m4b"), &art).unwrap();
        let squared = place("squared.png");
        assert!(!is_square(&art));
        assert!(art::square(&art, &squared));
        std::fs::remove_file(art).unwrap();
        assert!(is_square(&squared));
        check(squared);
        for (i, (title, author)) in [
            ("Dune", "Frank Herbert"),
            ("The Strange Case of Dr Jekyll & Mr Hyde", "Robert Louis Stevenson"),
            (
                "A Very Long Title That Goes On and On, With a Subtitle: Being the Complete and Unabridged History of Everything That Ever Happened to Anyone, Anywhere, Volume Two of Nine",
                "An Author Whose Name Is Also Much Too Long for One Line of the Cover",
            ),
            ("吾輩は猫である", "夏目 漱石"),
            ("Untitled", ""),
            ("Pneumonoultramicroscopicsilicovolcanoconiosis", "<A> & \"B\""),
        ]
        .into_iter()
        .enumerate()
        {
            let drawn = place(&format!("drawn-{i}.png"));
            assert!(art::draw(title, author, seed(title), &drawn));
            check(drawn);
        }
    }

    #[test]
    fn ids_look_like_asins() {
        let dir = std::env::temp_dir().join(format!("local-id-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.mp3");
        std::fs::write(&path, b"hello").unwrap();
        let id = identify(&path).unwrap();
        assert!(audible::Asin::new(id.clone()).is_ok());
        assert!(is_local(&audible::Asin::new(id).unwrap()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_change_to_the_list_is_seen_at_once() {
        let asin = audible::Asin::new("LOCAL00000000CAFE").unwrap();
        let sample: LocalBook = serde_json::from_value(serde_json::json!({
            "asin": asin.as_str(), "path": "/a.m4b", "title": "A", "duration_ms": 1, "added": 0,
        }))
        .unwrap();
        update(|list| list.push(sample)).unwrap();
        // Quicker than the file's clock, and marks of the same length.
        for title in ["B", "C", "D", "E"] {
            update(|list| {
                let book = list.iter_mut().find(|book| book.asin == asin.as_str());
                book.unwrap().title = title.into();
            })
            .unwrap();
            assert_eq!(book(&asin).unwrap().title, title);
        }
        // Another copy of the app writes the same file.
        {
            let _guard = LOCK.lock().unwrap();
            let mut list = books().to_vec();
            let book = list.iter_mut().find(|book| book.asin == asin.as_str());
            book.unwrap().title = "From elsewhere".into();
            std::fs::write(store_path().unwrap(), serde_json::to_vec(&list).unwrap()).unwrap();
        }
        assert_eq!(book(&asin).unwrap().title, "From elsewhere");
        remove(&asin).unwrap();
        assert!(book(&asin).is_none());
    }

    #[test]
    fn own_books_sit_among_audible_ones_by_date() {
        let book = |asin: &str, date: &str| -> audible::models::LibraryItem {
            serde_json::from_value(serde_json::json!({"asin": asin, "purchase_date": date}))
                .unwrap()
        };
        let mut items = vec![
            book("B000000002", "2026-12-01T10:00:00.000Z"),
            book("LOCAL0000000000", "2020-01-01T00:00:00+00:00"),
            book("B000000001", "2024-05-01T10:00:00.000Z"),
        ];
        let own = vec![
            book("LOCAL0000000002", "2026-12-22T10:00:00+00:00"),
            book("LOCAL0000000001", "2025-01-01T10:00:00+00:00"),
        ];
        merge_newest_first(&mut items, own);
        let order: Vec<_> = items.iter().map(|item| item.asin.as_str()).collect();
        assert_eq!(
            order,
            [
                "LOCAL0000000002",
                "B000000002",
                "LOCAL0000000001",
                "B000000001"
            ]
        );
    }

    #[test]
    fn titles_match_loosely() {
        let ours = title_words("High Output Management (Unabridged)");
        assert_eq!(ours, vec!["high", "output", "management"]);
        assert!(same_title(&ours, "High output management"));
        assert!(same_title(&ours, "High Output Management: A Guide"));
        assert!(!same_title(&ours, "High Output"));
        assert!(!same_title(&ours, "Management"));
    }

    #[test]
    fn chapter_series_distinguishes_unrelated_titles() {
        assert_eq!(chapter_series("Dune - Chapter 02"), Some("dune".into()));
        assert_eq!(chapter_series("Emma_ch.10"), Some("emma".into()));
        assert_eq!(chapter_series("1984"), None);
        assert_eq!(chapter_series("March 2025"), None);
        assert!(natural_key("Chapter 2") < natural_key("Chapter 10"));
    }

    #[test]
    fn ordered_tracks_share_one_timeline() {
        let track = |disc, number, name: &str| Track {
            book: serde_json::from_value(serde_json::json!({
                "asin": format!("LOCAL{disc}{number}"),
                "path": format!("Shelf/{name}.mp3"),
                "title": name, "added": 0, "duration_ms": 1500
            }))
            .unwrap(),
            album: "One book".into(),
            chapter: name.into(),
            disc,
            number,
            own: Vec::new(),
        };
        let books = group_tracks(
            vec![track(2, 1, "A"), track(1, 2, "B"), track(1, 1, "C")],
            false,
        )
        .unwrap();
        assert_eq!(books.len(), 1);
        let ReadBook { book, source, .. } = &books[0];
        assert_eq!(*source, ChapterSource::PerFile);
        assert_eq!(book.title, "One book");
        assert_eq!(book.duration_ms, 4500);
        assert_eq!(book.chapters[0].title, "C");
        assert_eq!(book.chapters[2].title, "A");
        assert_eq!(book.parts[2].start_ms, 3000);
    }

    #[test]
    fn one_folder_split_into_books_may_be_one() {
        let book = |path: &str| -> LocalBook {
            serde_json::from_value(serde_json::json!({
                "asin": path, "path": path, "title": path, "added": 0, "duration_ms": 1000
            }))
            .unwrap()
        };
        let books = vec![
            (book("/Dune/Disc 1/a.mp3"), ChapterSource::Missing, false),
            (book("/Dune/Disc 2/b.mp3"), ChapterSource::PerFile, false),
            (book("/Dune/c.m4b"), ChapterSource::Files, false),
            (book("/Other/d.mp3"), ChapterSource::Missing, false),
            // Tagged with their own albums: separate books, never asked.
            (book("/Pair/dune.mp3"), ChapterSource::Missing, true),
            (book("/Pair/emma.mp3"), ChapterSource::Missing, true),
            // Chapters from a list beside the audio count as its own.
            (book("/Dune/e.mp3"), ChapterSource::Libby, false),
            (book("/Dune/f.mp3"), ChapterSource::CueSheet, false),
        ];
        let books: Vec<ReadBook> = books
            .into_iter()
            .map(|(book, source, tagged)| ReadBook {
                book,
                source,
                tagged,
            })
            .collect();
        let groups = maybe_one(&books);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].folder, "Dune");
        assert_eq!(
            groups[0].asins,
            ["/Dune/Disc 1/a.mp3", "/Dune/Disc 2/b.mp3"]
        );
    }

    #[test]
    fn a_part_counts_only_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("local-part-{}", std::process::id()));
        let files = [
            "Book/Part01.mp3",
            "Book/Part02.mp3",
            "Book/Part03.mp3",
            "Book/notes.txt",
            "Book/Extras/Part09.mp3",
            "Dune/Disc 1/Track 01.mp3",
            "Dune/Disc 2/Track 01.mp3",
            "Downloads/01 Intro.mp3",
            "Downloads/Album/02 Song.mp3",
            "Downloads/Album/03 Song.mp3",
        ];
        for name in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        let part = |name: &str, imported: &[&str]| {
            let path = dir.join(name);
            let book: LocalBook = serde_json::from_value(serde_json::json!({
                "asin": "LOCAL", "path": path, "title": name, "added": 0, "duration_ms": 1000
            }))
            .unwrap();
            let imported: Vec<PathBuf> = imported.iter().map(|name| dir.join(name)).collect();
            part_of(&book, ChapterSource::Missing, &imported).map(|part| (part.part, part.of))
        };
        assert_eq!(
            part("Book/Part03.mp3", &["Book/Part03.mp3"]),
            Some((Some(3), 3))
        );
        assert_eq!(
            part("Dune/Disc 2/Track 01.mp3", &["Dune/Disc 2/Track 01.mp3"]),
            Some((Some(2), 2))
        );
        assert_eq!(
            part("Downloads/01 Intro.mp3", &["Downloads/01 Intro.mp3"]),
            None
        );
        assert_eq!(part("Book/Part01.mp3", &files[..3]), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_split() {
        assert_eq!(split_names(Some("A; B & C".into())), vec!["A", "B", "C"]);
    }
}
