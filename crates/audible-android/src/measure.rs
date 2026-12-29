//! How long a streamed book takes to make a sound, against a server as far away
//! and as slow as a phone's. Run it before and after a change:
//!
//! `cargo test --release -p audible-android measure -- --ignored --nocapture`

use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::account::Account;
use crate::stream::BookStream;
use crate::testing::{MemoryVault, encrypted, fixture, sign_in};

const ASIN: &str = "B002V5D7RU";
const ROUND_TRIP: Duration = Duration::from_millis(80);
/// TCP and TLS 1.3 take a round trip each before a new connection can ask.
const CONNECT: Duration = Duration::from_millis(160);
const BYTES_PER_SECOND: u64 = 1_000_000;
/// What the Kotlin side asks for at a time.
const READ: u32 = 256 * 1024;
/// Media3's buffer before it starts, a second, at 128 kbit/s.
const FIRST_SOUND: u64 = 16_000;
const SAMPLES_PER_CHUNK: u32 = 22;
const SAMPLE: u32 = 372;

fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = (payload.len() as u32 + 8).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn table(kind: &[u8; 4], head: &[u32], rows: impl Iterator<Item = u32>) -> Vec<u8> {
    let mut payload = vec![0; 4];
    for number in head.iter().copied().chain(rows) {
        payload.extend_from_slice(&number.to_be_bytes());
    }
    boxed(kind, &payload)
}

/// A book laid out as Audible's are: the tables first, then the sound with
/// each chapter's name in front of the chapter, far from the others.
struct Book {
    /// Everything before the sound.
    head: Vec<u8>,
    len: u64,
    names: Vec<u64>,
    names_track: usize,
}

impl Book {
    fn new(hours: u32, chapters: u32) -> Self {
        let chunks = hours * 3600 * 44_100 / 1024 / SAMPLES_PER_CHUNK;
        let samples = chunks * SAMPLES_PER_CHUNK;
        let every = chunks / chapters;
        let build = |sound: u32| {
            let at = |chunk: u32| {
                sound + chunk * SAMPLES_PER_CHUNK * SAMPLE + (chunk / every + 1).min(chapters) * 40
            };
            let names: Vec<u32> = (0..chapters).map(|n| at(n * every) - 40).collect();
            let fixture = encrypted();
            // The sample description of a real encrypted track.
            let entry = &fixture[8598..8704];
            let track = |handler: &[u8; 4], extra: Vec<u8>, tables: Vec<u8>| {
                let mut times = vec![0; 12];
                times.extend_from_slice(&44_100u32.to_be_bytes());
                times.extend_from_slice(&(samples * 1024).to_be_bytes());
                times.extend_from_slice(&[0; 4]);
                let mut handled = vec![0; 8];
                handled.extend_from_slice(handler);
                handled.extend_from_slice(&[0; 13]);
                let minf = boxed(b"minf", &boxed(b"stbl", &tables));
                let mdia = [boxed(b"mdhd", &times), boxed(b"hdlr", &handled), minf].concat();
                boxed(b"trak", &[extra, boxed(b"mdia", &mdia)].concat())
            };
            let audio = [
                entry.to_vec(),
                table(b"stts", &[1, samples, 1024], std::iter::empty()),
                table(b"stsc", &[1, 1, SAMPLES_PER_CHUNK, 1], std::iter::empty()),
                table(b"stsz", &[0, samples], (0..samples).map(|_| SAMPLE)),
                table(b"stco", &[chunks], (0..chunks).map(at)),
            ];
            let text = [
                boxed(
                    b"stsd",
                    &[&[0, 0, 0, 0, 0, 0, 0, 1], &boxed(b"text", &[0; 51])[..]].concat(),
                ),
                table(b"stts", &[1, chapters, 1024], std::iter::empty()),
                table(b"stsc", &[1, 1, 1, 1], std::iter::empty()),
                table(b"stsz", &[40, chapters], std::iter::empty()),
                table(b"stco", &[chapters], names.iter().copied()),
            ];
            let points = boxed(b"tref", &boxed(b"chap", &2u32.to_be_bytes()));
            let audio = track(b"soun", points, audio.concat());
            let text = track(b"text", Vec::new(), text.concat());
            let ftyp = boxed(b"ftyp", b"aaxc\0\0\0\x01aaxcM4B mp42isom");
            let names_track = ftyp.len() + 8 + audio.len();
            let mut head = [ftyp, boxed(b"moov", &[audio, text].concat())].concat();
            let end = sound + samples * SAMPLE + chapters * 40;
            head.extend_from_slice(&(end - head.len() as u32).to_be_bytes());
            head.extend_from_slice(b"mdat");
            (head, u64::from(end), names, names_track)
        };
        let sound = build(0).0.len() as u32;
        let (head, len, names, names_track) = build(sound);
        assert_eq!(head.len() as u32, sound);
        Self {
            head,
            len,
            names: names.into_iter().map(u64::from).collect(),
            names_track,
        }
    }

    fn bytes(&self, start: u64, end: u64) -> Vec<u8> {
        let mut out = vec![0x5A; (end - start) as usize];
        let head = self.head.get(start as usize..).unwrap_or_default();
        let known = head.len().min(out.len());
        out[..known].copy_from_slice(&head[..known]);
        out
    }
}

/// Serves a book over one shared, slow line, counting what was asked and sent.
struct Cdn {
    book: Book,
    requests: AtomicU64,
    asked: Mutex<Vec<(u64, u64)>>,
    sent: AtomicU64,
    line: tokio::sync::Mutex<()>,
}

impl Cdn {
    async fn start(book: Book) -> (Arc<Self>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let cdn = Arc::new(Self {
            book,
            requests: AtomicU64::new(0),
            asked: Mutex::default(),
            sent: AtomicU64::new(0),
            line: Default::default(),
        });
        let serving = cdn.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                tokio::spawn(serving.clone().serve(socket));
            }
        });
        (cdn, address)
    }

    async fn serve(self: Arc<Self>, socket: TcpStream) {
        socket.set_nodelay(true).ok();
        let (input, mut output) = socket.into_split();
        let mut lines = BufReader::new(input).lines();
        tokio::time::sleep(CONNECT).await;
        loop {
            let mut range = None;
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) if line.is_empty() => break,
                    Ok(Some(line)) => {
                        if let Some(asked) = line.to_lowercase().strip_prefix("range: bytes=") {
                            let (start, end) = asked.split_once('-').unwrap();
                            range = Some((
                                start.parse::<u64>().unwrap(),
                                end.parse::<u64>().unwrap().min(self.book.len - 1) + 1,
                            ));
                        }
                    }
                    _ => return,
                }
            }
            let (start, end) = range.unwrap();
            self.requests.fetch_add(1, SeqCst);
            self.asked.lock().unwrap().push((start, end));
            tokio::time::sleep(ROUND_TRIP).await;
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\ncontent-range: bytes {start}-{}/{}\r\n\r\n",
                end - start,
                end - 1,
                self.book.len
            );
            if output.write_all(head.as_bytes()).await.is_err() {
                return;
            }
            for piece in self.book.bytes(start, end).chunks(8 * 1024) {
                let line = self.line.lock().await;
                let time = Duration::from_micros(piece.len() as u64 * 1_000_000 / BYTES_PER_SECOND);
                tokio::time::sleep(time).await;
                drop(line);
                if output.write_all(piece).await.is_err() {
                    return;
                }
                self.sent.fetch_add(piece.len() as u64, SeqCst);
            }
        }
    }
}

/// Reads in the order Media3 1.11.2's `Mp4Extractor` and
/// `ProgressiveMediaPeriod` do.
struct Player<'a> {
    stream: Arc<BookStream>,
    book: &'a Book,
}

impl Player<'_> {
    async fn read(&self, from: u64, wanted: u64) {
        let mut got = 0;
        while got < wanted {
            let bytes = self.stream.clone().read(from + got, READ).await.unwrap();
            assert!(!bytes.is_empty());
            got += bytes.len() as u64;
        }
    }

    /// The tables, then every chapter's name, then the first sound, which it
    /// drops as soon as it learns where to start.
    async fn prepare(&self) {
        let head = self.book.head.len() as u64;
        self.read(0, head).await;
        let kind = self.book.names_track as u64 + 4;
        if self.stream.clone().read(kind, 4).await.unwrap() == b"trak" {
            for name in &self.book.names {
                self.read(*name, 40).await;
            }
        }
        let first = self.read(head, FIRST_SOUND);
        tokio::time::timeout(Duration::from_millis(5), first)
            .await
            .ok();
    }

    async fn sound_at(&self, share: f64) {
        self.read((self.book.len as f64 * share) as u64, FIRST_SOUND)
            .await;
    }
}

struct Stage<'a> {
    cdn: &'a Cdn,
    started: Instant,
    requests: u64,
    sent: u64,
}

impl<'a> Stage<'a> {
    fn start(cdn: &'a Cdn) -> Self {
        Self {
            cdn,
            started: Instant::now(),
            requests: cdn.requests.load(SeqCst),
            sent: cdn.sent.load(SeqCst),
        }
    }

    fn end(self, name: &str) {
        println!(
            "{name:<28}{:>7} ms {:>4} requests {:>7} KB",
            self.started.elapsed().as_millis(),
            self.cdn.requests.load(SeqCst) - self.requests,
            (self.cdn.sent.load(SeqCst) - self.sent) / 1000,
        );
    }
}

/// An account whose books come from `cdn`, and the server that says so.
async fn account_at(cdn: &str) -> (Arc<Account>, MockServer) {
    let server = MockServer::start().await;
    let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
    let license = fixture("license_aaxc.json").replace("https://dcdn.audible.example", cdn);
    Mock::given(path(format!("/1.0/content/{ASIN}/licenserequest")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(license)
                .set_delay(CONNECT + ROUND_TRIP),
        )
        .mount(&server)
        .await;
    (account, server)
}

async fn measure(name: &str, hours: u32, chapters: u32) {
    let (cdn, address) = Cdn::start(Book::new(hours, chapters)).await;
    let (account, _server) = account_at(&address).await;
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_str().unwrap().to_owned();
    println!(
        "{name}: {} MB, {} KB of tables",
        cdn.book.len / 1_000_000,
        cdn.book.head.len() / 1000
    );
    let open = || async {
        let stream = account.stream(ASIN.into(), folder.clone()).await.unwrap();
        Player {
            stream,
            book: &cdn.book,
        }
    };

    let stage = Stage::start(&cdn);
    let player = open().await;
    player.prepare().await;
    player.sound_at(0.4).await;
    stage.end("first play, mid-book");

    let stage = Stage::start(&cdn);
    player.sound_at(0.7).await;
    stage.end("seek");
    drop(player);
    tokio::time::sleep(Duration::from_secs(1)).await;

    let stage = Stage::start(&cdn);
    let player = open().await;
    player.prepare().await;
    player.sound_at(0.5).await;
    stage.end("again after a restart");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes a while; for comparing changes"]
async fn time_to_first_sound() {
    measure("6 hours, 10 chapters", 6, 10).await;
    measure("20 hours, 60 chapters", 20, 60).await;
}

/// Media3 fetches every chapter's name before it starts if it knows of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_player_is_not_told_where_the_chapter_names_are() {
    let (cdn, address) = Cdn::start(Book::new(1, 5)).await;
    let (account, _server) = account_at(&address).await;
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_str().unwrap().to_owned();
    let stream = account.stream(ASIN.into(), folder).await.unwrap();
    let kind = cdn.book.names_track as u64 + 4;
    assert_eq!(&cdn.book.bytes(kind, kind + 4), b"trak");
    assert_eq!(stream.read(kind, 4).await.unwrap(), b"free");
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_for_text_leaves_the_players_fetching_alone() {
    const PIECE: u64 = 100_000;
    let (cdn, address) = Cdn::start(Book::new(1, 5)).await;
    let (account, _server) = account_at(&address).await;
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_str().unwrap().to_owned();
    let stream = account.stream(ASIN.into(), folder).await.unwrap();
    let place = cdn.book.len / 2;
    stream.clone().read(place, READ).await.unwrap();
    let ahead = stream.ahead_now().expect("the player's read-ahead");

    // The same stretches the player is getting, twice at a time, and beyond.
    let readers = (0..45).flat_map(|n| [n, n]).map(|n| {
        let stream = stream.clone();
        tokio::spawn(async move { stream.read_beside(place + n * PIECE, READ).await.unwrap() })
    });
    for reader in readers.collect::<Vec<_>>() {
        assert!(!reader.await.unwrap().is_empty());
        assert_eq!(stream.ahead_now(), Some(ahead));
    }
    while stream.is_fetching_ahead() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(stream.is_kept(place, ahead.1), "the read-ahead was stopped");

    let mut asked = cdn.asked.lock().unwrap().clone();
    asked.sort_unstable();
    for pair in asked.windows(2) {
        assert!(pair[0].1 <= pair[1].0, "fetched twice: {pair:?}");
    }
}
