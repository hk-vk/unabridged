//! Keeps the listener's book trackers up to date with what they listen to here.
//!
//! What to tell them, and when, is decided in the `reading-log` crate. This
//! keeps the sign-ins in files of their own, catches the browser on its way
//! back from a tracker's page, and hears the player.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use reading_log::{
    Candidate, Choices, Config, Heard, HeardBook, LogError, ReadingLog, ShelfBook, SignIn, State,
    Tracker, Vault,
};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, mpsc};

use crate::*;

/// How often the log hears where a playing book is. Trackers hear of it far less often.
const HEAR_EVERY: Duration = Duration::from_secs(30);
/// How long a sign-in waits for the browser.
const BROWSER_PATIENCE: Duration = Duration::from_secs(10 * 60);
/// How long quitting waits for the last place to be written down.
const QUIT_PATIENCE: Duration = Duration::from_secs(1);

static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("reading-log")
        .enable_all()
        .build()
        .expect("the system can start threads")
});

/// The log stays open while the main window is closed, and only one may own its file.
static OPEN: Mutex<Option<Arc<Log>>> = Mutex::new(None);

/// How a sign-in on the page of `tracker` ended.
pub(crate) struct SignInEnd {
    pub tracker: Tracker,
    pub ending: Ending,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Ending {
    Connected,
    SaidNo,
    /// The browser never came back.
    Late,
    Failed(LogError),
}

enum Word {
    Heard(HeardBook, Heard),
    /// The book wasn't finished after all, on the day it was marked.
    Unfinished(String, String),
    /// Answers once everything before it was heard.
    Flush(std::sync::mpsc::Sender<()>),
}

/// The listener's reading log.
pub(crate) struct Log {
    core: ReadingLog,
    words: mpsc::UnboundedSender<Word>,
    /// There may be something to send.
    news: Notify,
    /// A tracker couldn't be reached, or asked for rest. More to tell doesn't
    /// make that sooner.
    resting: AtomicBool,
    /// Goes up when there may be something new to show.
    changes: AtomicU64,
    /// The sign-in waiting for the browser.
    waiting: Mutex<Option<tokio::task::AbortHandle>>,
    ended: Mutex<Option<SignInEnd>>,
}

impl Log {
    /// The log of this computer. Opens it the first time, and starts telling the trackers.
    pub fn open() -> anyhow::Result<Arc<Self>> {
        let mut open = lock(&OPEN);
        if let Some(log) = &*open {
            return Ok(log.clone());
        }
        let config = Config {
            // Off until literal.club agrees to people signing in to it here
            // with their password.
            literal: option_env!("UNABRIDGED_OFFER_LITERAL").is_some(),
            // Off until books in BookOrbit can be played here too.
            bookorbit: option_env!("UNABRIDGED_OFFER_BOOKORBIT").is_some(),
            server: None,
        };
        let log = Self::open_in(paths::support()?.join("Reading log"), config)?;
        Ok(open.insert(log).clone())
    }

    pub(crate) fn open_in(folder: PathBuf, config: Config) -> anyhow::Result<Arc<Self>> {
        let file = folder.join("log.json");
        let core = ReadingLog::open(file, config, Arc::new(Secrets(folder)))?;
        let (words, mut heard) = mpsc::unbounded_channel();
        let log = Arc::new(Self {
            core,
            words,
            news: Notify::new(),
            resting: AtomicBool::new(false),
            changes: AtomicU64::new(0),
            waiting: Mutex::new(None),
            ended: Mutex::new(None),
        });
        let ears = log.clone();
        RUNTIME.spawn(async move {
            while let Some(word) = heard.recv().await {
                match word {
                    Word::Heard(book, place) => {
                        if ears.core.hear(book, &place) && !ears.resting.load(Ordering::Relaxed) {
                            ears.news.notify_one();
                        }
                    }
                    Word::Unfinished(id, day) => ears.core.unfinish(&id, &day),
                    Word::Flush(done) => drop(done.send(())),
                }
            }
        });
        RUNTIME.spawn(log.clone().keep_telling());
        Ok(log)
    }

    async fn keep_telling(self: Arc<Self>) {
        loop {
            let wait = self.core.send(now_ms()).await;
            self.changed();
            let Some(seconds) = wait else {
                self.news.notified().await;
                continue;
            };
            self.resting.store(true, Ordering::Relaxed);
            let _ = tokio::time::timeout(Duration::from_secs(seconds), self.news.notified()).await;
            self.resting.store(false, Ordering::Relaxed);
        }
    }

    pub fn state(&self) -> State {
        self.core.state()
    }

    /// Goes up when there may be something new to show.
    pub fn changes(&self) -> u64 {
        self.changes.load(Ordering::Relaxed)
    }

    fn changed(&self) {
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    /// Hears where the listener is in `book`.
    pub fn hear(&self, book: HeardBook, position_ms: u64, finished: bool, settled: bool) {
        let heard = Heard {
            position_ms,
            finished,
            settled,
            at_ms: now_ms(),
            day: today(),
        };
        let _ = self.words.send(Word::Heard(book, heard));
    }

    /// Takes back that a book was finished today.
    pub fn unfinish(&self, id: &str) {
        let _ = self.words.send(Word::Unfinished(id.to_owned(), today()));
    }

    /// Waits until everything heard is written down, so the app can quit. What
    /// the trackers don't know yet is sent the next time it runs.
    pub fn flush(&self) {
        let (done, written) = std::sync::mpsc::channel();
        let _ = self.words.send(Word::Flush(done));
        let _ = written.recv_timeout(QUIT_PATIENCE);
    }

    pub fn choose(&self, choices: Choices) {
        self.core.choose(choices);
        self.news.notify_one();
    }

    pub fn keep_private(&self, id: &str, private: bool) {
        self.core.keep_private(id, private);
        self.news.notify_one();
    }

    pub fn choose_match(&self, tracker: Tracker, id: &str, book: &Candidate) {
        self.core.choose_match(tracker, id, book);
        self.news.notify_one();
    }

    /// Says that `tracker` doesn't have a book. The others still hear of it.
    pub fn leave_out(&self, tracker: Tracker, id: &str) {
        self.core.leave_out(tracker, id);
    }

    /// Starts signing in on a page of `tracker`, and returns that page. How it
    /// ends comes from [`Self::take_ended`]. Takes a while, so not on the main thread.
    pub fn start(self: &Arc<Self>, tracker: Tracker, server: &str) -> Result<String, LogError> {
        RUNTIME.block_on(async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(other)?;
            let home = format!("http://{}/", listener.local_addr().map_err(other)?);
            let page = self.core.start(tracker, server, &home).await?;
            let log = self.clone();
            let state = state_of(&page).to_owned();
            let task = RUNTIME.spawn(async move {
                let back = wait_for_browser(listener, &state);
                let ending = match tokio::time::timeout(BROWSER_PATIENCE, back).await {
                    Ok(Ok((address, stream))) => {
                        let result = log.core.finish(&format!("{home}{address}"), now_ms()).await;
                        answer(stream, tracker, &result).await;
                        match result {
                            Ok(Some(_)) => Ending::Connected,
                            Ok(None) => Ending::SaidNo,
                            Err(error) => Ending::Failed(error),
                        }
                    }
                    Ok(Err(error)) => Ending::Failed(other(error)),
                    Err(_) => Ending::Late,
                };
                *lock(&log.ended) = Some(SignInEnd { tracker, ending });
                log.changed();
                log.news.notify_one();
            });
            if let Some(old) = lock(&self.waiting).replace(task.abort_handle()) {
                old.abort();
            }
            Ok(page)
        })
    }

    /// Stops waiting for the browser.
    pub fn cancel(&self) {
        if let Some(waiting) = lock(&self.waiting).take() {
            waiting.abort();
        }
        *lock(&self.ended) = None;
    }

    /// How the last sign-in in the browser ended, once.
    pub fn take_ended(&self) -> Option<SignInEnd> {
        lock(&self.ended).take()
    }

    /// Signs in without a browser. Takes a while, so not on the main thread.
    pub fn sign_in(&self, with: SignIn) -> Result<(), LogError> {
        let result = RUNTIME.block_on(self.core.sign_in(with, now_ms()));
        self.changed();
        self.news.notify_one();
        result
    }

    /// Books on `tracker` that the book `id` may be, for `words` or else for its
    /// title. Takes a while, so not on the main thread.
    pub fn candidates(
        &self,
        tracker: Tracker,
        id: &str,
        words: &str,
    ) -> Result<Vec<Candidate>, LogError> {
        RUNTIME.block_on(self.core.candidates(tracker, id, Some(words), now_ms()))
    }

    pub fn disconnect(self: &Arc<Self>, tracker: Tracker) {
        let log = self.clone();
        RUNTIME.spawn(async move {
            let telling = log.core.disconnect(tracker);
            tokio::pin!(telling);
            // It is forgotten here at once. Only telling the tracker takes time.
            let told = tokio::time::timeout(Duration::ZERO, &mut telling).await;
            log.changed();
            if told.is_err() {
                telling.await;
            }
        });
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn today() -> String {
    chrono::Local::now().date_naive().to_string()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn other(error: std::io::Error) -> LogError {
    LogError::Other(error.to_string())
}

/// What the page sends back, so that the answer is known to be to this sign-in.
fn state_of(address: &str) -> &str {
    let query = address.split_once('?').map_or("", |(_, query)| query);
    let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    pairs
        .find(|(key, _)| *key == "state")
        .map_or("", |(_, state)| state)
}

/// The address the browser comes back on, without the part before its path, and
/// the connection to answer on. Any page can open this address, so nothing
/// without `state` counts.
async fn wait_for_browser(
    listener: TcpListener,
    state: &str,
) -> std::io::Result<(String, TcpStream)> {
    // Browsers also open connections they never use, so none may hold up the others.
    let (found, mut next) = mpsc::channel(1);
    loop {
        tokio::select! {
            connection = listener.accept() => {
                let (mut stream, _) = connection?;
                let (found, state) = (found.clone(), state.to_owned());
                tokio::spawn(async move {
                    let asked = tokio::time::timeout(Duration::from_secs(5), asked_for(&mut stream));
                    let Ok(Some(address)) = asked.await else { return };
                    if !state.is_empty() && state_of(&address) == state {
                        let _ = found.send((address, stream)).await;
                    } else {
                        let none = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = stream.write_all(none.as_bytes()).await;
                    }
                });
            }
            Some(found) = next.recv() => return Ok(found),
        }
    }
}

/// The path and query a browser asks for, without the slash before them.
async fn asked_for(stream: &mut TcpStream) -> Option<String> {
    let mut lines = BufReader::new(stream.take(16 * 1024)).lines();
    let first = lines.next_line().await.ok()??;
    // The rest is read too, as some systems drop the answer otherwise.
    while lines
        .next_line()
        .await
        .ok()?
        .is_some_and(|line| !line.is_empty())
    {}
    let path = first.strip_prefix("GET /")?.split(' ').next()?;
    Some(path.to_owned())
}

/// Shows in the browser how it went.
async fn answer(
    mut stream: TcpStream,
    tracker: Tracker,
    result: &Result<Option<Tracker>, LogError>,
) {
    let name = tracker.name();
    let title = match result {
        Ok(Some(_)) => format!("Connected to {name}"),
        Ok(None) => format!("{name} isn’t connected"),
        Err(_) => format!("Couldn’t connect to {name}"),
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"color-scheme\" content=\"light dark\">\
        <title>{title}</title><body style=\"font-family:system-ui,sans-serif;padding:48px;text-align:center\">\
        <h2>{title}</h2><p>You can close this tab and return to Unabridged.</p></body></html>"
    );
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        page.len()
    );
    let _ = stream.write_all((head + &page).as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// The sign-in of each tracker, in a file of its own that only this person can read.
struct Secrets(PathBuf);

impl Secrets {
    fn of(&self, tracker: Tracker) -> PathBuf {
        self.0
            .join(format!("{}.json", tracker.name().to_lowercase()))
    }
}

impl Vault for Secrets {
    fn load(&self, tracker: Tracker) -> Option<Vec<u8>> {
        std::fs::read(self.of(tracker)).ok()
    }

    fn save(&self, tracker: Tracker, secret: Vec<u8>) -> Result<(), String> {
        paths::write_private(&self.of(tracker), &secret).map_err(|error| error.to_string())
    }

    fn delete(&self, tracker: Tracker) {
        let _ = std::fs::remove_file(self.of(tracker));
    }
}

/// The book the log is hearing of.
pub(crate) struct Hearing {
    asin: audible::Asin,
    place_ms: u64,
    told: Instant,
}

impl Shell {
    /// Tells the log where the listener is while a book plays, and once more
    /// when they stop. Only listening counts, so a book that is merely open, or
    /// whose place came from another device, says nothing.
    pub(crate) fn tick_reading_log(&mut self, cx: &mut Context<Self>) {
        let Some(log) = self.reading_log.clone() else {
            return;
        };
        if let Some(end) = log.take_ended() {
            self.tracker_answered(end, cx);
        }
        if self.log_view.shown != log.changes() {
            self.log_view.shown = log.changes();
            cx.notify();
        }
        let playing = self.player.as_ref().filter(|active| {
            active.player.is_ready()
                && !active.player.failed()
                && (active.player.is_playing() || active.player.is_buffering())
        });
        // A book marked as finished may play on. That isn't listening to it again.
        let done = self.log_done.as_ref();
        if playing.is_none_or(|active| Some(&active.asin) != done) {
            self.log_done = None;
        }
        let playing = playing.filter(|_| self.log_done.is_none());
        let playing = playing.map(|active| {
            let place_ms = (active.player.position().max(0.) * 1000.) as u64;
            (active.asin.clone(), place_ms)
        });
        let same = match (&self.log_hearing, &playing) {
            (Some(hearing), Some((asin, _))) => hearing.asin == *asin,
            _ => false,
        };
        if !same {
            self.settle_reading_log();
        }
        let Some((asin, place_ms)) = playing else {
            return;
        };
        match &mut self.log_hearing {
            Some(hearing) if hearing.told.elapsed() < HEAR_EVERY => hearing.place_ms = place_ms,
            _ => {
                if let Some(book) = self.heard_book(&asin) {
                    log.hear(book, place_ms, false, false);
                }
                self.log_hearing = Some(Hearing {
                    asin,
                    place_ms,
                    told: Instant::now(),
                });
            }
        }
    }

    /// The listener stopped: the last place heard is worth sending.
    fn settle_reading_log(&mut self) {
        let Some(hearing) = self.log_hearing.take() else {
            return;
        };
        if let (Some(log), Some(book)) = (&self.reading_log, self.heard_book(&hearing.asin)) {
            log.hear(book, hearing.place_ms, false, true);
        }
    }

    /// Writes down the last place before the app quits.
    pub(crate) fn close_reading_log(&mut self) {
        self.settle_reading_log();
        if let Some(log) = &self.reading_log {
            log.flush();
        }
    }

    /// Tells the log that the listener finished a book, by listening or by marking it.
    pub(crate) fn log_finished(&mut self, asin: &audible::Asin) {
        // The last minutes don't count as more listening.
        self.log_hearing.take_if(|hearing| hearing.asin == *asin);
        self.log_done = Some(asin.clone());
        if let (Some(log), Some(book)) = (&self.reading_log, self.heard_book(asin)) {
            let end_ms = book.length_ms;
            log.hear(book, end_ms, true, true);
        }
    }

    /// Takes back that a book was finished, if that was today.
    pub(crate) fn log_unfinished(&mut self, asin: &audible::Asin) {
        self.log_done = None;
        if let Some(log) = &self.reading_log {
            log.unfinish(asin.as_str());
        }
    }

    /// What helps a tracker to know a book, or none for a podcast, which they don't have.
    fn heard_book(&self, asin: &audible::Asin) -> Option<HeardBook> {
        let Account::Ready(library) = &self.account else {
            return None;
        };
        if library.episodes.contains_key(asin) {
            return None;
        }
        let item = library.find(asin)?;
        if item.parent_asin.is_some() || podcasts::has_episodes(item) {
            return None;
        }
        let playing = self.player.as_ref().filter(|active| active.asin == *asin);
        let played_ms = playing.map(|active| (active.player.duration().max(0.) * 1000.) as u64);
        let listed_ms = u64::from(item.runtime_length_min.unwrap_or(0)) * 60_000;
        let server = abs::book_meta(asin);
        let known = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        Some(HeardBook {
            id: asin.as_str().to_owned(),
            title: item.title.clone()?,
            author: item.author_names(),
            isbn: known(server.as_ref().and_then(|meta| meta.isbn.clone())),
            asin: match server {
                Some(meta) => known(meta.catalog_asin),
                None if local::is_local(asin) || abs::is_abs(asin) => None,
                None => Some(asin.as_str().to_owned()),
            },
            length_ms: played_ms.filter(|ms| *ms > 0).unwrap_or(listed_ms),
        })
    }

    /// The books the listener started or finished, for the list that Goodreads
    /// and StoryGraph import.
    pub(crate) fn shelf_books(&self) -> Vec<ShelfBook> {
        let Account::Ready(library) = &self.account else {
            return Vec::new();
        };
        let books = library.items.iter().filter(|item| {
            let started = books::book_progress(item).is_some_and(|percent| percent > 0.);
            !podcasts::has_episodes(item) && (started || books::book_finished(item))
        });
        books
            .filter_map(|item| {
                let day = library.listened.get(item.asin.as_str());
                let day = day.and_then(|at| chrono::DateTime::from_timestamp(*at, 0));
                Some(ShelfBook {
                    title: item.title.clone()?,
                    author: item.author_names(),
                    isbn: abs::book_meta(&item.asin).and_then(|meta| meta.isbn),
                    finished: books::book_finished(item),
                    day: day.map(|at| at.with_timezone(&chrono::Local).date_naive().to_string()),
                })
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::{Value, json};
    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    use super::*;

    /// A log that talks to a stand-in for Hardcover, which finds every book.
    pub(crate) struct World {
        pub log: Arc<Log>,
        server: MockServer,
        folder: tempfile::TempDir,
    }

    impl World {
        pub fn new() -> Self {
            let server = RUNTIME.block_on(async {
                let server = MockServer::start().await;
                let answers = Mock::given(any()).respond_with(hardcover);
                answers.mount(&server).await;
                server
            });
            let folder = tempfile::tempdir().unwrap();
            let config = Config {
                literal: true,
                bookorbit: true,
                server: Some(server.uri()),
            };
            let log = Log::open_in(folder.path().to_owned(), config).unwrap();
            Self {
                log,
                server,
                folder,
            }
        }

        /// What the browser shows after coming back from `page` with `answer`.
        pub fn browse(&self, page: &str, answer: &str) -> String {
            let (_, back) = page.split_once("redirect_uri=").unwrap();
            let back = back.split('&').next().unwrap();
            let back = back.replace("%3A", ":").replace("%2F", "/");
            let address = format!("{back}?{answer}");
            RUNTIME.block_on(async { reqwest::get(address).await.unwrap().text().await.unwrap() })
        }

        pub fn connect(&self) {
            let page = self.log.start(Tracker::Hardcover, "").unwrap();
            let shown = self.browse(&page, &format!("code=yes&state={}", state_of(&page)));
            assert!(shown.contains("Connected to Hardcover"), "{shown}");
        }

        /// How the sign-in ended. The browser can have its page a moment sooner.
        pub fn ended(&self) -> SignInEnd {
            for _ in 0..200 {
                if let Some(end) = self.log.take_ended() {
                    return end;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("the sign-in didn't end");
        }

        /// The statuses Hardcover was given, in order, once there are `count`.
        pub fn statuses(&self, count: usize) -> Vec<i64> {
            for _ in 0..200 {
                let requests = RUNTIME.block_on(self.server.received_requests()).unwrap();
                let told = requests.iter().filter_map(|request| {
                    let body: Value = serde_json::from_slice(&request.body).ok()?;
                    body["variables"]["object"]["status_id"].as_i64()
                });
                let told: Vec<_> = told.collect();
                if told.len() >= count {
                    return told;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("Hardcover wasn't told");
        }
    }

    fn hardcover(request: &Request) -> ResponseTemplate {
        let ok = |body: Value| ResponseTemplate::new(200).set_body_json(body);
        let data = |body: Value| ok(json!({ "data": body }));
        if request.url.path() == "/oauth2/token" {
            return ok(json!({
                "access_token": "token", "refresh_token": "refresh", "expires_in": 604_800,
            }));
        }
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let query = body["query"].as_str().unwrap_or_default();
        let status = &body["variables"]["object"]["status_id"];
        if query.contains(" me {") {
            data(json!({ "me": [{ "id": 5, "username": "ada" }] }))
        } else if query.contains("search(") {
            let found = json!({ "id": "1", "title": "Dune", "author_names": ["Frank Herbert"] });
            let hits = json!({ "hits": [{ "document": found }] });
            data(json!({ "search": { "error": null, "results": hits } }))
        } else if query.contains("insert_user_book(") {
            let entry =
                json!({ "id": 7, "status_id": status, "edition": null, "user_book_reads": [] });
            data(json!({ "insert_user_book": { "error": null, "user_book": entry } }))
        } else {
            data(json!({ "editions": [], "user_books": [] }))
        }
    }

    fn dune() -> HeardBook {
        HeardBook {
            id: "B1".into(),
            title: "Dune".into(),
            author: "Frank Herbert".into(),
            isbn: None,
            asin: None,
            length_ms: 36_000_000,
        }
    }

    #[test]
    fn a_sign_in_comes_back_from_the_browser_and_a_finished_book_is_told() {
        let world = World::new();
        let page = world.log.start(Tracker::Hardcover, "").unwrap();
        // Any page can open this address, so one without the right state changes nothing.
        assert_eq!(world.browse(&page, "code=yes&state=guess"), "");
        assert!(world.log.take_ended().is_none());
        let back = format!("code=yes&state={}", state_of(&page));
        assert!(
            world
                .browse(&page, &back)
                .contains("Connected to Hardcover")
        );
        let end = world.ended();
        assert_eq!(
            (end.tracker, end.ending),
            (Tracker::Hardcover, Ending::Connected)
        );
        assert_eq!(world.log.state().trackers[0].user.as_deref(), Some("ada"));

        world.log.hear(dune(), 36_000_000, true, true);
        assert_eq!(world.statuses(1), [3]);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let secret = world.folder.path().join("hardcover.json");
            let mode = std::fs::metadata(&secret).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "only this person can read it");
        }
        world.log.disconnect(Tracker::Hardcover);
        for _ in 0..100 {
            if world.log.state().trackers[0].user.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!world.folder.path().join("hardcover.json").exists());
    }

    #[test]
    fn saying_no_in_the_browser_connects_nothing() {
        let world = World::new();
        let page = world.log.start(Tracker::Hardcover, "").unwrap();
        let no = format!("error=access_denied&state={}", state_of(&page));
        assert!(world.browse(&page, &no).contains("isn’t connected"));
        assert_eq!(world.ended().ending, Ending::SaidNo);
    }

    #[test]
    fn what_was_heard_is_written_down_before_quitting() {
        let world = World::new();
        world.connect();
        world.log.hear(dune(), 60_000, false, true);
        world.log.flush();
        let saved = std::fs::read_to_string(world.folder.path().join("log.json")).unwrap();
        assert!(saved.contains("Frank Herbert"));
    }
}
