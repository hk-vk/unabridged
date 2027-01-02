//! The reading log against stand-ins for the trackers' servers, which answer as
//! their docs say and remember what they are told.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use reading_log::{
    BookOn, Candidate, Choices, Config, Heard, HeardBook, LogError, ReadingLog, SignIn, Standing,
    Tracker, Vault,
};
use serde_json::{Value, json};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const HOME: &str = "unabridged://";
const HOUR: u64 = 3_600_000;
const START: i64 = 1_798_700_000_000;
const MINUTE: i64 = 60_000;

#[derive(Default)]
struct Safe(Mutex<HashMap<Tracker, Vec<u8>>>);

impl Vault for Safe {
    fn load(&self, tracker: Tracker) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(&tracker).cloned()
    }

    fn save(&self, tracker: Tracker, secret: Vec<u8>) -> Result<(), String> {
        self.0.lock().unwrap().insert(tracker, secret);
        Ok(())
    }

    fn delete(&self, tracker: Tracker) {
        self.0.lock().unwrap().remove(&tracker);
    }
}

type Answers = Box<dyn Fn(&mut Site, &Request) -> ResponseTemplate + Send + Sync>;

/// What a stand-in remembers.
#[derive(Default)]
struct Site {
    /// The listener's entry for the one book it has.
    entry: Option<Value>,
    /// Everything that changed something, in order.
    told: Vec<Value>,
    /// Answers the next requests with these instead.
    trouble: Vec<ResponseTemplate>,
    /// What came in, as "POST /path".
    asked: Vec<String>,
    /// Hardcover's tokens, by how often they were given out.
    tokens: u32,
}

struct World {
    server: MockServer,
    site: Arc<Mutex<Site>>,
    safe: Arc<Safe>,
    folder: tempfile::TempDir,
    log: ReadingLog,
    now: Mutex<i64>,
}

impl World {
    async fn new(answers: Answers) -> Self {
        let server = MockServer::start().await;
        let site = Arc::new(Mutex::new(Site::default()));
        let remembers = site.clone();
        Mock::given(any())
            .respond_with(move |request: &Request| {
                let site = &mut *remembers.lock().unwrap();
                site.asked
                    .push(format!("{} {}", request.method, request.url.path()));
                if !site.trouble.is_empty() {
                    return site.trouble.remove(0);
                }
                answers(site, request)
            })
            .mount(&server)
            .await;
        let safe = Arc::new(Safe::default());
        let folder = tempfile::tempdir().unwrap();
        let log = open(&server, &folder, &safe);
        Self {
            server,
            site,
            safe,
            folder,
            log,
            now: Mutex::new(START),
        }
    }

    fn now(&self) -> i64 {
        *self.now.lock().unwrap()
    }

    fn wait(&self, minutes: i64) {
        *self.now.lock().unwrap() += minutes * MINUTE;
    }

    fn site(&self) -> std::sync::MutexGuard<'_, Site> {
        self.site.lock().unwrap()
    }

    fn told(&self) -> Vec<Value> {
        std::mem::take(&mut self.site().told)
    }

    fn hear(&self, position_ms: u64, finished: bool, settled: bool) -> bool {
        let heard = Heard {
            position_ms,
            finished,
            settled,
            at_ms: self.now(),
            day: "2026-12-31".into(),
        };
        self.log.hear(dune(), &heard)
    }

    /// Listens from `from` for two minutes, and stops.
    async fn listen(&self, from: u64) -> Option<u64> {
        self.hear(from, false, false);
        self.wait(2);
        self.hear(from + 2 * MINUTE as u64, false, true);
        self.log.send(self.now()).await
    }

    async fn finish_book(&self) -> Option<u64> {
        self.wait(1);
        self.hear(10 * HOUR, true, true);
        self.log.send(self.now()).await
    }

    async fn connect_hardcover(&self) {
        let page = self.log.start(Tracker::Hardcover, "", HOME).await.unwrap();
        let back = self.back("hardcover", &page, "code=yes");
        let connected = self.log.finish(&back, self.now()).await.unwrap();
        assert_eq!(connected, Some(Tracker::Hardcover));
    }

    fn back(&self, tracker: &str, page: &str, answer: &str) -> String {
        let page = url::Url::parse(page).unwrap();
        let state = page.query_pairs().find(|(key, _)| key == "state").unwrap();
        format!("{HOME}{tracker}/callback?{answer}&state={}", state.1)
    }

    fn user(&self, tracker: Tracker) -> Option<String> {
        let state = self.log.state();
        let mut trackers = state.trackers.into_iter();
        trackers.find(|state| state.tracker == tracker)?.user
    }

    fn needs_sign_in(&self) -> bool {
        self.log
            .state()
            .trackers
            .iter()
            .any(|tracker| tracker.needs_sign_in)
    }

    fn unmatched(&self) -> Vec<String> {
        let books = self.log.state().books.into_iter();
        books
            .filter(|book| book.on.iter().any(|on| on.standing == Standing::Unsure))
            .map(|book| book.id)
            .collect()
    }

    /// Whether the one book is logged, and how it stands on Hardcover.
    fn book(&self) -> (bool, Option<BookOn>) {
        let book = self.log.state().books.remove(0);
        (book.logged, book.on.into_iter().next())
    }
}

fn open(server: &MockServer, folder: &tempfile::TempDir, safe: &Arc<Safe>) -> ReadingLog {
    let config = Config {
        bookorbit: true,
        server: Some(server.uri()),
    };
    ReadingLog::open(folder.path().join("log.json"), config, safe.clone()).unwrap()
}

fn dune() -> HeardBook {
    HeardBook {
        id: "audible:B1".into(),
        title: "Dune".into(),
        author: "Frank Herbert".into(),
        isbn: None,
        asin: Some("B1".into()),
        length_ms: 10 * HOUR,
    }
}

fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn data(data: Value) -> ResponseTemplate {
    ok(json!({ "data": data }))
}

/// The book it finds, by Audible's id or by its title.
struct Hardcover {
    by_number: bool,
    title: &'static str,
}

fn hardcover(books: Hardcover) -> Answers {
    Box::new(move |site, request| {
        let text = String::from_utf8_lossy(&request.body).into_owned();
        match request.url.path() {
            "/oauth2/token" => {
                site.tokens += 1;
                let n = site.tokens;
                if text.contains("refresh_token") && !text.contains(&format!("refresh{}", n - 1)) {
                    return ResponseTemplate::new(400).set_body_string("used before");
                }
                return ok(json!({
                    "access_token": format!("token{n}"), "refresh_token": format!("refresh{n}"),
                    "expires_in": 604_800, "token_type": "Bearer",
                }));
            }
            "/oauth2/revoke" => {
                site.told.push(text.into());
                return ok(json!({}));
            }
            _ => {}
        }
        let token = format!("Bearer token{}", site.tokens);
        assert_eq!(request.headers["authorization"], token.as_str());
        let body: Value = serde_json::from_str(&text).unwrap();
        let query = body["query"].as_str().unwrap();
        let object = &body["variables"]["object"];
        let entry = |status: &Value| {
            json!({
                "id": 7, "status_id": status,
                "edition": { "reading_format_id": 2, "audio_seconds": 36_000, "pages": null },
                "user_book_reads": if *status == 2 { json!([{ "id": 70, "edition": null }]) } else { json!([]) },
            })
        };
        if query.contains(" me {") {
            data(json!({ "me": [{ "id": 5, "username": "ada" }] }))
        } else if query.contains("canonical_id") {
            let editions = if books.by_number {
                json!([{ "id": 11, "book_id": 1, "reading_format_id": 2, "book": { "canonical_id": null } }])
            } else {
                json!([])
            };
            data(json!({ "editions": editions }))
        } else if query.contains("search(") {
            let found = json!({ "id": "1", "title": books.title, "author_names": ["Frank Herbert"], "pages": 600 });
            data(
                json!({ "search": { "error": null, "results": { "hits": [{ "document": found }] } } }),
            )
        } else if query.contains("audio_seconds: {_is_null: false}") {
            data(json!({ "editions": [
                { "id": 12, "audio_seconds": 20_000 }, { "id": 11, "audio_seconds": 36_100 },
            ] }))
        } else if query.contains("query Entry") {
            data(json!({ "user_books": site.entry.iter().collect::<Vec<_>>() }))
        } else {
            site.told.push(object.clone());
            if query.contains("update_user_book_read(") {
                return data(json!({ "update_user_book_read": { "error": null, "id": 70 } }));
            }
            let entry = entry(&object["status_id"]);
            site.entry = Some(entry.clone());
            let name = if query.contains("insert_user_book(") {
                "insert_user_book"
            } else {
                "update_user_book"
            };
            data(json!({ name: { "error": null, "user_book": entry } }))
        }
    })
}

const FOUND: Hardcover = Hardcover {
    by_number: true,
    title: "Dune",
};

#[tokio::test]
async fn a_book_goes_from_started_to_finished_on_hardcover() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    assert_eq!(world.user(Tracker::Hardcover).as_deref(), Some("ada"));

    assert_eq!(world.listen(HOUR).await, None);
    let told = world.told();
    assert_eq!(told.len(), 2);
    assert_eq!(told[0]["book_id"], 1);
    assert_eq!(told[0]["edition_id"], 11);
    assert_eq!(told[0]["status_id"], 2);
    assert_eq!(told[0]["user_start_date"], "2026-12-31");
    assert_eq!(told[1]["progress_seconds"], 3720);

    // Nothing new, nothing sent.
    let asked = world.site().asked.len();
    assert_eq!(world.log.send(world.now()).await, None);
    assert_eq!(world.site().asked.len(), asked);

    // While they listen it hears of it every ten minutes at most.
    world.wait(5);
    assert!(!world.hear(HOUR + 7 * 60_000, false, false));
    world.wait(6);
    assert!(world.hear(HOUR + 13 * 60_000, false, false));
    world.log.send(world.now()).await;
    assert_eq!(world.told()[0]["progress_seconds"], 4380);

    world.finish_book().await;
    let told = world.told();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["status_id"], 3);
    assert_eq!(told[0]["user_date"], "2026-12-31");

    // Finishing it again says nothing new.
    assert!(!world.hear(10 * HOUR, true, true));
}

#[tokio::test]
async fn a_book_only_marked_as_finished_has_no_start() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.finish_book().await;
    let told = world.told();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["status_id"], 3);
    assert_eq!(told[0]["user_date"], "2026-12-31");
    assert_eq!(told[0].get("user_start_date"), None);
}

#[tokio::test]
async fn opening_a_book_for_a_moment_logs_nothing() {
    let world = World::new(hardcover(FOUND)).await;
    assert!(!world.hear(HOUR, false, true), "nobody is connected");
    world.connect_hardcover().await;
    assert!(!world.hear(HOUR, false, false));
    world.wait(5);
    assert!(!world.hear(HOUR + 3000, false, true), "they didn't listen");
    assert_eq!(world.log.send(world.now()).await, None);
    assert!(world.told().is_empty());
}

#[tokio::test]
async fn progress_never_finishes_a_book_by_itself() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(10 * HOUR - 120_000).await;
    assert_eq!(world.told()[1]["progress_seconds"], 35_999);
}

#[tokio::test]
async fn a_book_they_marked_as_read_themselves_is_left_alone() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.site().entry = Some(json!({ "id": 7, "status_id": 3 }));
    // The last chapters, after marking it early.
    world.listen(9 * HOUR).await;
    world.finish_book().await;
    assert!(world.told().is_empty());

    // Listening again from the start is a new time through it.
    world.wait(60);
    world.listen(60_000).await;
    let told = world.told();
    assert_eq!(told[0]["status_id"], 2);
    assert_eq!(told[0].get("book_id"), None);
}

#[tokio::test]
async fn nothing_is_lost_without_a_connection() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.site().trouble = vec![ResponseTemplate::new(503)];
    assert_eq!(world.listen(HOUR).await, Some(60));
    assert!(world.told().is_empty());
    // It said to leave it alone for a minute.
    let asked = world.site().asked.len();
    assert_eq!(world.log.send(world.now() + 20_000).await, Some(40));
    assert_eq!(world.site().asked.len(), asked);

    // The app closes and opens again.
    let log = open(&world.server, &world.folder, &world.safe);
    world.wait(2);
    assert_eq!(log.send(world.now()).await, None);
    assert_eq!(world.told()[0]["status_id"], 2);
}

#[tokio::test]
async fn finishing_a_book_offline_outlives_the_last_minutes_and_a_new_start() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    world.told();
    world.site().trouble = vec![ResponseTemplate::new(503)];
    world.finish_book().await;
    // The player says once more where it stopped, and they start over.
    assert!(!world.hear(10 * HOUR, false, true));
    assert!(!world.hear(60_000, false, false));
    world.wait(5);
    world.log.send(world.now()).await;
    assert_eq!(world.told()[0]["status_id"], 3);
    world.listen(60_000).await;
    assert_eq!(world.told()[0]["status_id"], 2);
}

#[tokio::test]
async fn a_tracker_that_asks_for_rest_gets_it() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    let busy = ResponseTemplate::new(429).insert_header("retry-after", "300");
    world.site().trouble = vec![busy];
    assert_eq!(world.listen(HOUR).await, Some(300));
}

#[tokio::test]
async fn an_answer_that_makes_no_sense_is_tried_again_later() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    world.told();
    world.site().trouble = vec![ok(json!({ "errors": [{ "message": "no" }] }))];
    assert_eq!(world.finish_book().await, Some(600));
    assert!(world.told().is_empty());
    world.wait(11);
    assert_eq!(world.log.send(world.now()).await, None);
    assert_eq!(world.told()[0]["status_id"], 3);
}

#[tokio::test]
async fn a_sign_in_is_renewed_once_and_kept() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.wait(8 * 24 * 60);
    world.listen(HOUR).await;
    assert_eq!(world.told().len(), 2);
    assert_eq!(world.site().tokens, 2);
    // The next app start uses the new one.
    let log = open(&world.server, &world.folder, &world.safe);
    world.finish_book().await;
    log.send(world.now()).await;
    assert!(!world.needs_sign_in());
    assert_eq!(world.site().tokens, 2);
}

#[tokio::test]
async fn a_sign_in_that_ended_there_asks_for_a_new_one() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.site().trouble = vec![ResponseTemplate::new(401)];
    assert_eq!(world.listen(HOUR).await, None);
    assert!(world.needs_sign_in());
    // What they listened to meanwhile is told once they are back.
    world.connect_hardcover().await;
    assert!(!world.needs_sign_in());
    world.log.send(world.now()).await;
    assert_eq!(world.told()[0]["status_id"], 2);
}

#[tokio::test]
async fn a_computer_signs_in_on_an_address_of_its_own() {
    let world = World::new(hardcover(FOUND)).await;
    let home = "http://127.0.0.1:4321/";
    let page = world.log.start(Tracker::Hardcover, "", home).await.unwrap();
    let asked = url::Url::parse(&page).unwrap();
    let back = asked.query_pairs().find(|(key, _)| key == "redirect_uri");
    assert_eq!(back.unwrap().1, format!("{home}hardcover/callback"));
    let phone = world.back("hardcover", &page, "code=yes");
    let computer = phone.replace(HOME, home);
    let finish = async |address: &str| world.log.finish(address, world.now()).await;
    assert!(matches!(finish(&phone).await, Err(LogError::Rejected(_))));
    assert_eq!(finish(&computer).await, Ok(Some(Tracker::Hardcover)));
}

#[tokio::test]
async fn only_the_answer_to_our_own_question_signs_in() {
    let world = World::new(hardcover(FOUND)).await;
    let page = world.log.start(Tracker::Hardcover, "", HOME).await.unwrap();
    assert!(page.contains("code_challenge_method=S256"));
    let finish = async |address: &str| world.log.finish(address, world.now()).await;
    let rejected = |result| matches!(result, Err(LogError::Rejected(_)));
    assert!(rejected(
        finish("unabridged://hardcover/callback?code=a&state=b").await
    ));
    assert!(rejected(
        finish("unabridged://hardcover/callback?code=a").await
    ));
    assert!(rejected(finish("unabridged://elsewhere?code=a").await));
    let elsewhere = world.back("hardcover", &page, "code=a&iss=https%3A%2F%2Fevil.example");
    assert!(rejected(finish(&elsewhere).await));
    let no = world.back("hardcover", &page, "error=access_denied");
    assert_eq!(finish(&no).await, Ok(None));
    assert!(rejected(finish(&no).await), "it only counts once");
    assert_eq!(world.user(Tracker::Hardcover), None);
}

#[tokio::test]
async fn a_book_without_a_number_is_found_by_its_title_and_length() {
    let world = World::new(hardcover(Hardcover {
        by_number: false,
        title: "Dune",
    }))
    .await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    let told = world.told();
    assert_eq!(told[0]["book_id"], 1);
    assert_eq!(told[0]["edition_id"], 11);
}

#[tokio::test]
async fn a_book_that_isnt_clear_waits_for_the_listener() {
    let world = World::new(hardcover(Hardcover {
        by_number: false,
        title: "Dune Messiah",
    }))
    .await;
    world.connect_hardcover().await;
    assert_eq!(world.listen(HOUR).await, None);
    assert!(world.told().is_empty());
    assert_eq!(world.unmatched(), ["audible:B1"]);

    let id = "audible:B1";
    let candidates = world
        .log
        .candidates(Tracker::Hardcover, id, None, world.now());
    let candidate = candidates.await.unwrap().remove(0);
    assert_eq!(candidate.title, "Dune Messiah");
    assert_eq!(candidate.audio_seconds, Some(36_100));
    world.log.choose_match(Tracker::Hardcover, id, &candidate);
    assert!(world.unmatched().is_empty());
    world.log.send(world.now()).await;
    assert_eq!(world.told()[0]["status_id"], 2);
}

/// Listens to `title` for two minutes, which is known to Hardcover as "Dune".
async fn listen_to(world: &World, title: &str, finished: bool) {
    let book = HeardBook {
        title: title.into(),
        ..dune()
    };
    for (position_ms, finished) in [(HOUR, false), (HOUR + 2 * MINUTE as u64, finished)] {
        let heard = Heard {
            position_ms,
            finished,
            settled: true,
            at_ms: world.now(),
            day: "2026-12-31".into(),
        };
        world.log.hear(book.clone(), &heard);
        world.wait(2);
    }
    world.log.send(world.now()).await;
}

async fn choose_dune(world: &World) {
    let id = "audible:B1";
    let found = world
        .log
        .candidates(Tracker::Hardcover, id, None, world.now());
    let found = found.await.unwrap().remove(0);
    world.log.choose_match(Tracker::Hardcover, id, &found);
    world.log.send(world.now()).await;
}

#[tokio::test]
async fn the_end_of_a_part_is_not_the_end_of_the_book() {
    for title in ["Dune: Part One", "Dune (1 of 2)"] {
        // Even though Hardcover knows its number, as an edition of the whole book.
        let world = World::new(hardcover(FOUND)).await;
        world.connect_hardcover().await;
        listen_to(&world, title, true).await;
        assert!(world.told().is_empty(), "{title}");
        assert_eq!(world.unmatched(), ["audible:B1"]);

        choose_dune(&world).await;
        let told = world.told();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["status_id"], 2);
    }
}

#[tokio::test]
async fn the_end_of_the_last_part_is_the_end_of_the_book() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    listen_to(&world, "Dune (2 of 2)", true).await;
    choose_dune(&world).await;
    assert_eq!(world.told()[0]["status_id"], 3);
}

#[tokio::test]
async fn a_wrong_match_can_be_put_right_or_left_out() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    assert_eq!(world.told()[0]["book_id"], 1);
    let their_title = || world.book().1.unwrap().their_title;
    assert_eq!(world.book().1.unwrap().standing, Standing::Found);

    let other = Candidate {
        book_id: "2".into(),
        edition_id: None,
        title: "Dune Messiah".into(),
        author: "Frank Herbert".into(),
        audio_seconds: None,
        pages: None,
    };
    world.site().entry = None;
    world
        .log
        .choose_match(Tracker::Hardcover, "audible:B1", &other);
    assert_eq!(their_title().as_deref(), Some("Dune Messiah"));
    world.log.send(world.now()).await;
    assert_eq!(world.told()[0]["book_id"], 2);

    world.log.keep_private("audible:B1", true);
    assert!(!world.book().0);
    world.listen(2 * HOUR).await;
    assert!(world.told().is_empty());

    // It stays in the list, so it can be switched on again with its match.
    world.log.keep_private("audible:B1", false);
    assert_eq!(their_title().as_deref(), Some("Dune Messiah"));
    assert!(world.book().0);
    world.wait(60);
    world.listen(3 * HOUR).await;
    assert!(!world.told().is_empty());
}

#[tokio::test]
async fn private_books_stay_private() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.hear(HOUR, false, false);
    world.log.keep_private("audible:B1", true);
    world.listen(HOUR).await;
    assert!(!world.hear(10 * HOUR, true, true));
    world.log.send(world.now()).await;
    assert!(world.told().is_empty());
    // Nor what was heard meanwhile, once it is logged again.
    world.log.keep_private("audible:B1", false);
    world.log.send(world.now()).await;
    let told = world.told();
    assert!(told.iter().all(|told| told["status_id"] != 3), "{told:?}");
}

#[tokio::test]
async fn only_what_they_chose_is_sent() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.log.choose(Choices {
        status: false,
        progress: true,
    });
    world.listen(HOUR).await;
    assert!(world.told().is_empty());

    world.log.choose(Choices {
        status: true,
        progress: false,
    });
    world.wait(60);
    world.listen(2 * HOUR).await;
    let told = world.told();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["status_id"], 2);
    world.finish_book().await;
    assert_eq!(world.told()[0]["status_id"], 3);
}

#[tokio::test]
async fn disconnecting_forgets_everything_and_says_so() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.hear(HOUR, false, true);
    world.log.disconnect(Tracker::Hardcover).await;
    assert_eq!(world.user(Tracker::Hardcover), None);
    assert!(world.safe.load(Tracker::Hardcover).is_none());
    let told = world.told();
    assert!(told[0].as_str().unwrap().contains("token=refresh1"));
    let saved = std::fs::read_to_string(world.folder.path().join("log.json")).unwrap();
    assert!(!saved.contains("Dune") && !saved.contains("ada"));
    world.listen(HOUR).await;
    assert!(world.told().is_empty());
}

#[tokio::test]
async fn the_log_never_holds_a_sign_in() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    let saved = std::fs::read_to_string(world.folder.path().join("log.json")).unwrap();
    assert!(saved.contains("Dune"));
    assert!(!saved.contains("token1") && !saved.contains("refresh1"));
}

fn literal() -> Answers {
    Box::new(|site, request| {
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        let query = body["query"].as_str().unwrap();
        if query.contains("login(") {
            return if query.contains(r#"password: "it's \"right\"""#) {
                data(json!({ "login": { "token": "t", "profile": { "handle": "ada" } } }))
            } else {
                ok(json!({ "errors": [{ "message": "Bad password: it's wrong" }] }))
            };
        }
        assert_eq!(request.headers["authorization"], "Bearer t");
        if query.contains("searchBookV2") {
            data(json!({ "searchBookV2": [
                { "id": "b0", "title": "Dune Messiah", "authors": [{ "name": "Frank Herbert" }] },
                { "id": "b1", "title": "Dune", "authors": [{ "name": "Frank Herbert" }] },
            ] }))
        } else if query.contains("myReadingStates") {
            data(json!({ "myReadingStates": site.entry.iter().collect::<Vec<_>>() }))
        } else {
            for status in ["IS_READING", "FINISHED"] {
                if query.contains(status) {
                    site.entry = Some(json!({ "bookId": "b1", "status": status }));
                }
            }
            site.told.push(query.into());
            data(json!({}))
        }
    })
}

#[tokio::test]
async fn literal_hears_of_a_book_too() {
    let world = World::new(literal()).await;
    let sign_in = |password: &str| SignIn::Literal {
        email: "ada@example.com".into(),
        password: password.into(),
    };
    let wrong = world.log.sign_in(sign_in("it's wrong"), world.now()).await;
    let Err(LogError::SignedOut(why)) = wrong else {
        panic!("{wrong:?}");
    };
    assert!(!why.contains("it's wrong"), "their password isn't in it");
    let right = world.log.sign_in(sign_in(r#"it's "right""#), world.now());
    right.await.unwrap();
    assert_eq!(world.user(Tracker::Literal).as_deref(), Some("ada"));

    world.listen(HOUR).await;
    world.finish_book().await;
    let told = world.told();
    let told: Vec<_> = told.iter().map(|query| query.as_str().unwrap()).collect();
    assert_eq!(told.len(), 3);
    assert!(told[0].contains(r#"bookId: "b1", readingStatus: IS_READING"#));
    assert!(told[1].contains("progress: 10, capacity: 100, unit: Percent"));
    assert!(told[2].contains("readingStatus: FINISHED"));
}

#[tokio::test]
async fn literal_says_only_in_words_that_a_sign_in_ended() {
    let world = World::new(literal()).await;
    let with = SignIn::Literal {
        email: "ada@example.com".into(),
        password: r#"it's "right""#.into(),
    };
    world.log.sign_in(with, world.now()).await.unwrap();
    let ended = json!({ "errors": [{ "message": "Unauthenticated user" }], "data": null });
    world.site().trouble = vec![ok(ended)];
    world.listen(HOUR).await;
    assert!(world.needs_sign_in());
}

fn neodb() -> Answers {
    Box::new(|site, request| {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let path = request.url.path();
        match path {
            "/api/v1/apps" => {
                let form = url::form_urlencoded::parse(&request.body);
                let app: HashMap<_, _> = form.into_owned().collect();
                assert_eq!(app["redirect_uris"], "unabridged://neodb/callback");
                assert_eq!(app["scopes"], "read write");
                return ok(json!({ "client_id": "id", "client_secret": "secret" }));
            }
            "/oauth/token" => return ok(json!({ "access_token": "t", "token_type": "Bearer" })),
            "/oauth/revoke" => {
                site.told.push("revoked".into());
                return ok(json!({}));
            }
            _ => assert_eq!(request.headers["authorization"], "Bearer t"),
        }
        let post = request.method.as_str() == "POST";
        match path {
            "/api/me" => ok(json!({ "username": "ada" })),
            "/api/me/preference" => ok(json!({ "default_visibility": 1 })),
            "/api/catalog/search" => ok(json!({ "data": [
                { "uuid": "print", "title": "Dune", "author": ["Frank Herbert"], "format": "paperback" },
                { "uuid": "old", "title": "Dune", "author": ["Frank Herbert"], "format": "audiobook" },
            ] })),
            "/api/me/shelf/item/old" => ResponseTemplate::new(302)
                .insert_header("location", "/api/me/shelf/item/audio")
                .set_body_json(json!({ "message": "merged" })),
            "/api/me/shelf/item/audio" if post => {
                site.entry = Some(body.clone());
                site.told.push(body);
                ok(json!({ "message": "OK" }))
            }
            "/api/me/shelf/item/audio" => match &site.entry {
                Some(mark) => ok(mark.clone()),
                None => ResponseTemplate::new(404).set_body_json(json!({ "message": "none" })),
            },
            "/api/me/shelf/item/audio/progress" => {
                site.told.push(body);
                ok(json!({}))
            }
            _ => panic!("{path}"),
        }
    })
}

#[tokio::test]
async fn neodb_keeps_what_they_wrote_themselves() {
    let world = World::new(neodb()).await;
    let server = world.server.uri();
    let page = world
        .log
        .start(Tracker::NeoDb, &server, HOME)
        .await
        .unwrap();
    assert!(page.starts_with(&format!("{server}/oauth/authorize?")));
    let back = world.back("neodb", &page, "code=yes");
    let connected = world.log.finish(&back, world.now()).await;
    assert_eq!(connected, Ok(Some(Tracker::NeoDb)));
    let user = world.user(Tracker::NeoDb).unwrap();
    assert!(user.starts_with("ada@127.0.0.1"), "{user}");

    world.listen(HOUR).await;
    let told = world.told();
    assert_eq!(told[0]["shelf_type"], "progress");
    assert_eq!(told[0]["visibility"], 1, "as they show new marks");
    assert_eq!(told[0]["post_to_fediverse"], false);
    assert_eq!(told[1], json!({ "type": "percentage", "value": "10" }));

    // They rate it and write about it meanwhile.
    world.site().entry = Some(json!({
        "shelf_type": "progress", "visibility": 2, "comment_text": "Sand!",
        "rating_grade": 9, "tags": ["desert"],
    }));
    world.finish_book().await;
    let told = world.told();
    assert_eq!(told[0]["shelf_type"], "complete");
    assert_eq!(told[0]["visibility"], 2);
    assert_eq!(told[0]["comment_text"], "Sand!");
    assert_eq!(told[0]["rating_grade"], 9);
    assert_eq!(told[0]["tags"], json!(["desert"]));

    world.log.disconnect(Tracker::NeoDb).await;
    assert_eq!(world.told(), ["revoked"]);
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    ReadOnly,
    ReadWrite,
}

fn bookorbit(key: Key, title: &'static str) -> Answers {
    Box::new(move |site, request| {
        assert_eq!(request.headers["authorization"], "Bearer bok_key");
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let path = request.url.path().strip_prefix("/api/v1/").unwrap();
        let change = request.method.as_str() != "GET";
        if change && key == Key::ReadOnly {
            let error = json!({ "message": "read-only", "errorCode": "API_KEY_READ_ONLY" });
            return ResponseTemplate::new(403).set_body_json(error);
        }
        match path {
            "auth/me" => ok(json!({ "id": 3, "username": "ada", "name": "Ada" })),
            "books/0/status" => ResponseTemplate::new(404).set_body_json(json!({})),
            "books/search" => ok(json!([
                { "id": 4, "title": title, "authors": ["Frank Herbert"], "formats": ["epub"] },
                { "id": 5, "title": title, "authors": ["Frank Herbert"], "formats": ["m4b"] },
            ])),
            "books/5" => ok(json!({ "id": 5, "readStatus": site.entry })),
            "books/5/status" => {
                site.entry = Some(json!({ "status": body["status"] }));
                site.told.push(body);
                ok(json!({}))
            }
            "audiobooks/5/manifest" => ok(json!({ "revision": "abc", "assets": [
                { "assetId": "aud_1", "durationMs": HOUR }, { "assetId": "aud_2", "durationMs": 9 * HOUR },
            ] })),
            "audiobooks/5/playback-state" if change => {
                site.told.push(body);
                ok(json!({}))
            }
            // Nothing was played yet, which it answers without a body.
            "audiobooks/5/playback-state" => ResponseTemplate::new(200),
            _ => panic!("{path}"),
        }
    })
}

async fn connect_bookorbit(world: &World) -> Result<(), LogError> {
    let with = SignIn::BookOrbit {
        server: world.server.uri(),
        key: " bok_key\n".into(),
    };
    world.log.sign_in(with, world.now()).await
}

#[tokio::test]
async fn bookorbit_gets_the_place_in_the_right_file() {
    let world = World::new(bookorbit(Key::ReadWrite, "Dune")).await;
    connect_bookorbit(&world).await.unwrap();
    assert_eq!(world.user(Tracker::BookOrbit).as_deref(), Some("Ada"));
    world.listen(HOUR).await;
    let told = world.told();
    assert_eq!(
        told[0],
        json!({ "status": "reading", "startedAt": "2026-12-31" })
    );
    assert_eq!(told[1]["assetId"], "aud_2");
    assert_eq!(told[1]["positionMs"], 120_000);
    assert_eq!(told[1]["baseRevision"], 0);
    assert_eq!(told[1]["manifestRevision"], "abc");

    world.finish_book().await;
    let finished = json!({ "status": "read", "finishedAt": "2026-12-31" });
    assert_eq!(world.told(), [finished]);

    // Listening again is a word of its own there.
    world.wait(60);
    world.listen(60_000).await;
    assert_eq!(world.told()[0]["status"], "rereading");
}

#[tokio::test]
async fn bookorbit_needs_a_key_that_may_write() {
    let world = World::new(bookorbit(Key::ReadOnly, "Dune")).await;
    assert_eq!(connect_bookorbit(&world).await, Err(LogError::ReadOnly));
    assert_eq!(world.user(Tracker::BookOrbit), None);
}

#[tokio::test]
async fn a_book_bookorbit_doesnt_have_is_no_reason_to_ask() {
    let world = World::new(bookorbit(Key::ReadWrite, "Children of Dune")).await;
    connect_bookorbit(&world).await.unwrap();
    assert_eq!(world.listen(HOUR).await, None);
    assert!(world.told().is_empty());
    assert!(world.unmatched().is_empty());
}

#[tokio::test]
async fn a_book_one_tracker_lacks_is_settled_there_alone() {
    let world = World::new(hardcover(Hardcover {
        by_number: false,
        title: "Dune Messiah",
    }))
    .await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    assert_eq!(world.unmatched(), ["audible:B1"]);
    world.log.leave_out(Tracker::Hardcover, "audible:B1");
    assert!(world.unmatched().is_empty());
    let (logged, on) = world.book();
    assert!(logged, "the others still hear of it");
    assert_eq!(on.unwrap().standing, Standing::Absent);
    world.wait(60);
    world.listen(3 * HOUR).await;
    assert!(world.told().is_empty());
}

#[tokio::test]
async fn a_switch_can_be_turned_back_where_it_was() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.log.keep_private("new", true);
    world.log.keep_private("new", false);
    assert!(world.book().0, "it is still listed");
}

#[tokio::test]
async fn a_finish_taken_back_the_same_day_isnt_sent() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(7 * HOUR).await;
    world.told();
    world.hear(10 * HOUR, true, true);
    world.log.unfinish("audible:B1", "2026-12-31");
    world.log.send(world.now()).await;
    assert!(world.told().iter().all(|told| told["status_id"] != 3));
    // The real end still counts.
    world.wait(60);
    world.finish_book().await;
    assert!(world.told().iter().any(|told| told["status_id"] == 3));
}

#[tokio::test]
async fn a_book_is_logged_again_after_its_finish_is_taken_back() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(HOUR).await;
    world.finish_book().await;
    world.told();
    world.log.unfinish("audible:B1", "2026-12-31");
    world.log.send(world.now()).await;
    assert!(world.told().is_empty(), "nothing was heard since");

    world.wait(60);
    world.listen(2 * HOUR).await;
    assert_eq!(world.told()[0]["status_id"], 2);
    world.finish_book().await;
    assert!(world.told().iter().any(|told| told["status_id"] == 3));
}

#[tokio::test]
async fn playing_on_after_marking_it_as_finished_isnt_listening_again() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    world.listen(3 * HOUR).await;
    world.finish_book().await;
    world.told();
    world.wait(60);
    world.listen(3 * HOUR).await;
    assert!(world.told().is_empty());
}

#[tokio::test]
async fn a_tracker_this_build_doesnt_offer_is_forgotten() {
    let world = World::new(hardcover(FOUND)).await;
    world.connect_hardcover().await;
    let file = world.folder.path().join("log.json");
    let saved = std::fs::read_to_string(&file).unwrap();
    // As if they had connected BookOrbit, in a build that offered it.
    let name = serde_json::to_string(&Tracker::Hardcover).unwrap();
    let other = serde_json::to_string(&Tracker::BookOrbit).unwrap();
    std::fs::write(&file, saved.replace(&name, &other)).unwrap();
    world.safe.save(Tracker::BookOrbit, vec![1]).unwrap();
    let config = Config {
        bookorbit: false,
        server: None,
    };
    let log = ReadingLog::open(file, config, world.safe.clone()).unwrap();
    assert!(log.state().trackers.iter().all(|one| one.user.is_none()));
    assert!(world.safe.load(Tracker::BookOrbit).is_none());
    let heard = Heard {
        position_ms: HOUR,
        finished: false,
        settled: true,
        at_ms: START,
        day: "2026-12-31".into(),
    };
    assert!(!log.hear(dune(), &heard));
}
