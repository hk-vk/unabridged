//! What was heard, what each tracker was told of it, and what is still to be told.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::bookorbit::BookOrbit;
use crate::error::LogError;
use crate::hardcover::Hardcover;
use crate::http;
use crate::literal::Literal;
use crate::matching::{Part, part, search_words};
use crate::model::{
    BookOn, Candidate, Choices, Config, Heard, HeardBook, LoggedBook, SignIn, Standing, State,
    Tracker, TrackerState, Vault,
};
use crate::neodb::NeoDb;
use crate::service::{Found, Look, Outcome, Pending, Session, User, Want};

const MINUTE_MS: i64 = 60_000;
/// A book counts as started once it was listened to for this long, so opening
/// one for a moment logs nothing.
const STARTED_AFTER_MS: i64 = MINUTE_MS;
/// While someone listens, a tracker hears of their progress this often.
const PROGRESS_EVERY_MS: i64 = 10 * MINUTE_MS;
/// Progress smaller than this isn't worth a request.
const LEAST_PROGRESS_MS: u64 = 60_000;
/// How often a book being listened to is written to disk.
const SAVE_EVERY_MS: i64 = MINUTE_MS;
/// The books remembered. The ones heard longest ago go first.
const MOST_BOOKS: usize = 300;
/// How often a tracker may turn a finished book down before it isn't told again.
const MOST_TRIES: u32 = 5;
/// Renew a sign-in this long before it runs out.
const RENEW_EARLY_MS: i64 = 60 * MINUTE_MS;
const FIRST_RETRY_SECONDS: u64 = 30;
const LAST_RETRY_SECONDS: u64 = 30 * 60;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    choices: Choices,
    private_books: BTreeSet<String>,
    books: BTreeMap<String, Entry>,
    accounts: BTreeMap<Tracker, Account>,
}

/// Where the listener is in one book.
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    book: HeardBook,
    /// Counts the times through it, so listening again is told apart.
    listen: u32,
    first_ms: i64,
    first_day: String,
    first_position_ms: u64,
    position_ms: u64,
    heard_ms: i64,
    settled: bool,
    finished_day: Option<String>,
}

/// The listener's account with one tracker, while it is connected.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Account {
    /// Their name there.
    user: String,
    user_id: i64,
    connected_ms: i64,
    needs_sign_in: bool,
    /// None is a book that wasn't found with certainty.
    matches: BTreeMap<String, Option<Found>>,
    /// The ones the listener said it doesn't have. They have no match either.
    absent: BTreeSet<String>,
    sent: BTreeMap<String, Sent>,
}

/// What a tracker was last told of a book.
#[derive(Clone, Serialize, Deserialize)]
struct Sent {
    listen: u32,
    position_ms: u64,
    at_ms: i64,
    /// Nothing more to say about this time through it.
    over: bool,
    /// Whether the tracker ever took something about this time through it.
    taken: bool,
    /// How often in a row it didn't.
    refused: u32,
}

/// What there is to tell one tracker.
struct Work {
    jobs: Vec<Job>,
    choices: Choices,
    user_id: i64,
    /// [`Shared::changes`] when this was put together, and [`Shared::picks`].
    change: u32,
    picks: u32,
}

struct Job {
    entry: Entry,
    found: Option<Found>,
    first: bool,
}

/// What the vault holds for a tracker.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Secret {
    session: Option<Session>,
    pending: Option<Pending>,
}

struct Shared {
    saved: Saved,
    saved_ms: i64,
    /// Goes up when someone connects or disconnects, so work that began before can tell.
    changes: [u32; Tracker::ALL.len()],
    /// Goes up when someone says which book it is, so what was said of another one doesn't count.
    picks: u32,
    /// Books whose switch was used since the start. They stay in the list, so it can be turned back.
    switched: BTreeSet<String>,
    quiet_until_ms: [i64; Tracker::ALL.len()],
    failures: u32,
}

/// The trackers this build can talk to.
struct Services {
    hardcover: Hardcover,
    literal: Literal,
    neodb: NeoDb,
    bookorbit: Option<BookOrbit>,
}

/// The listener's reading log. One at a time, as it owns its file.
pub struct ReadingLog {
    file: PathBuf,
    services: Services,
    vault: Arc<dyn Vault>,
    shared: Mutex<Shared>,
    /// One conversation with the trackers at a time: a sign-in can only be renewed once.
    turn: tokio::sync::Mutex<()>,
}

impl ReadingLog {
    /// Opens the log kept in `file`. The vault keeps the sign-ins.
    pub fn open(file: PathBuf, config: Config, vault: Arc<dyn Vault>) -> Result<Self, LogError> {
        let mut saved: Saved = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let http = http::client()?;
        let server = config.server.as_deref();
        let services = Services {
            hardcover: Hardcover::new(http.clone(), server),
            literal: Literal::new(http.clone(), server),
            neodb: NeoDb::new(http.clone()),
            bookorbit: config.bookorbit.then(|| BookOrbit::new(http)),
        };
        // Nobody could disconnect one that an earlier build offered.
        saved.accounts.retain(|&tracker, _| {
            let offered = services.offers(tracker);
            if !offered {
                vault.delete(tracker);
            }
            offered
        });
        Ok(Self {
            file,
            services,
            vault,
            shared: Mutex::new(Shared {
                saved,
                saved_ms: 0,
                changes: [0; Tracker::ALL.len()],
                picks: 0,
                switched: BTreeSet::new(),
                quiet_until_ms: [0; Tracker::ALL.len()],
                failures: 0,
            }),
            turn: tokio::sync::Mutex::new(()),
        })
    }

    /// How things are.
    pub fn state(&self) -> State {
        let shared = self.shared();
        let saved = &shared.saved;
        let trackers = Tracker::ALL
            .into_iter()
            .filter(|&tracker| self.services.offers(tracker))
            .map(|tracker| match saved.accounts.get(&tracker) {
                Some(account) => TrackerState {
                    tracker,
                    user: Some(account.user.clone()),
                    needs_sign_in: account.needs_sign_in,
                },
                None => TrackerState {
                    tracker,
                    user: None,
                    needs_sign_in: false,
                },
            });
        State {
            trackers: trackers.collect(),
            choices: saved.choices.clone(),
            books: saved.logged_books(&shared.switched),
        }
    }

    /// Changes what is sent.
    pub fn choose(&self, choices: Choices) {
        let shared = &mut *self.shared();
        shared.saved.choices = choices;
        self.save(&shared.saved);
    }

    /// Never sends a book to any tracker, or does again. What is heard of it until then isn't kept.
    pub fn keep_private(&self, id: &str, private: bool) {
        let shared = &mut *self.shared();
        shared.switched.insert(id.to_owned());
        let saved = &mut shared.saved;
        if private {
            saved.private_books.insert(id.to_owned());
        } else {
            saved.private_books.remove(id);
        }
        self.save(saved);
    }

    /// Takes back that a book was finished on `day`, which is today: that was a
    /// mistake. A tracker that heard of it already keeps it, until they listen on.
    pub fn unfinish(&self, id: &str, day: &str) {
        let shared = &mut *self.shared();
        let saved = &mut shared.saved;
        let finished = saved
            .books
            .get(id)
            .and_then(|entry| entry.finished_day.as_deref());
        if finished != Some(day) {
            return;
        }
        // The place went to the end with the mark, so the next one heard starts anew.
        saved.books.remove(id);
        for account in saved.accounts.values_mut() {
            account.sent.remove(id);
        }
        // What is being sent of it no longer counts.
        shared.picks += 1;
        self.save(&shared.saved);
    }

    /// Hears where the listener is in `book`. Says whether there is something to send.
    pub fn hear(&self, book: HeardBook, heard: &Heard) -> bool {
        let shared = &mut *self.shared();
        let saved = &mut shared.saved;
        if saved.accounts.is_empty()
            || book.length_ms == 0
            || saved.private_books.contains(&book.id)
        {
            return false;
        }
        let id = book.id.clone();
        let before = saved.books.get(&id);
        let over = before.filter(|entry| entry.finished_day.is_some());
        if let Some(entry) = over {
            // Finishing it once is enough. Listening again begins at the beginning, so
            // playing on from where they marked it isn't that.
            let again = heard.position_ms > 0 && heard.position_ms < book.length_ms / 20;
            // It can wait until the trackers know that they finished it.
            let owed = |account: &Account| account.is_due(entry, &saved.choices, i64::MAX);
            if heard.finished || !again || saved.accounts.values().any(owed) {
                return false;
            }
        }
        let new = before.is_none() || over.is_some();
        let listen = over.map_or(1, |entry| entry.listen + 1);
        let place = Entry {
            listen,
            first_ms: heard.at_ms,
            first_day: heard.day.clone(),
            first_position_ms: heard.position_ms,
            position_ms: heard.position_ms.min(book.length_ms),
            heard_ms: heard.at_ms,
            settled: heard.settled,
            finished_day: heard.finished.then(|| heard.day.clone()),
            book,
        };
        let entry = match saved.books.remove(&id) {
            Some(before) if !new => Entry {
                listen: before.listen,
                first_ms: before.first_ms,
                first_day: before.first_day,
                first_position_ms: before.first_position_ms,
                ..place
            },
            _ => place,
        };
        saved.books.insert(id, entry);
        saved.prune();
        let worth_saving = new
            || heard.finished
            || heard.settled
            || heard.at_ms - shared.saved_ms >= SAVE_EVERY_MS;
        if worth_saving {
            shared.saved_ms = heard.at_ms;
            self.save(&shared.saved);
        }
        let saved = &shared.saved;
        let mut accounts = saved.accounts.values();
        accounts.any(|account| account.due(saved, heard.at_ms).next().is_some())
    }

    /// Tells the trackers what they don't know yet. Returns in how many seconds
    /// to try again, or none when there is nothing left to tell.
    pub async fn send(&self, now_ms: i64) -> Option<u64> {
        let _turn = self.turn.lock().await;
        let mut wait: Option<u64> = None;
        let mut failed = false;
        for tracker in Tracker::ALL {
            let result = self.tell(tracker, now_ms).await;
            let shared = &mut *self.shared();
            let seconds = match result {
                // Until they sign in again there is nothing to do.
                Ok(()) | Err(LogError::SignedOut(_) | LogError::ReadOnly) => continue,
                Err(LogError::Busy(seconds)) => {
                    let until_ms = now_ms.saturating_add_unsigned(seconds.saturating_mul(1000));
                    shared.quiet_until_ms[tracker as usize] = until_ms;
                    seconds
                }
                Err(_) => {
                    failed = true;
                    (FIRST_RETRY_SECONDS << shared.failures.min(10)).min(LAST_RETRY_SECONDS)
                }
            };
            wait = Some(wait.map_or(seconds, |other| other.min(seconds)));
        }
        let shared = &mut *self.shared();
        shared.failures = if failed { shared.failures + 1 } else { 0 };
        if wait.is_none() && shared.saved.owes_finish() {
            wait = Some(PROGRESS_EVERY_MS as u64 / 1000);
        }
        wait
    }

    /// Starts signing in to Hardcover, or to the NeoDB `server`. Returns the
    /// page to open in a browser. It comes back to an address that starts with
    /// `home`, such as "unabridged://".
    pub async fn start(
        &self,
        tracker: Tracker,
        server: &str,
        home: &str,
    ) -> Result<String, LogError> {
        let _turn = self.turn.lock().await;
        let (page, pending) = match tracker {
            Tracker::Hardcover => {
                let back = format!("{home}hardcover/callback");
                self.services.hardcover.sign_in(back)?
            }
            Tracker::NeoDb => {
                let back = format!("{home}neodb/callback");
                self.services.neodb.sign_in(server, back).await?
            }
            Tracker::Literal | Tracker::BookOrbit => {
                return Err(LogError::Other("it has no page to sign in on".into()));
            }
        };
        // Until they are back, the old sign-in still counts.
        let mut secret = self.secret(tracker);
        secret.pending = Some(pending);
        self.keep(tracker, &secret)?;
        Ok(page)
    }

    /// Ends a sign-in with the address the browser came back on. Returns the
    /// tracker that is connected now, or none when the listener said no.
    pub async fn finish(&self, address: &str, now_ms: i64) -> Result<Option<Tracker>, LogError> {
        let _turn = self.turn.lock().await;
        let back = address.split(['?', '#']).next().unwrap_or_default();
        let waiting = [Tracker::Hardcover, Tracker::NeoDb]
            .into_iter()
            .find_map(|tracker| {
                let mut secret = self.secret(tracker);
                let pending = secret.pending.take_if(|pending| pending.back == back)?;
                Some((tracker, secret, pending))
            });
        let (Some((tracker, secret, pending)), Ok(address)) = (waiting, Url::parse(address)) else {
            return Err(LogError::Rejected("nobody is signing in there".into()));
        };
        let session = match tracker {
            Tracker::Hardcover => {
                let hardcover = &self.services.hardcover;
                hardcover.came_back(&address, &pending, now_ms).await?
            }
            _ => self.services.neodb.came_back(&address, &pending).await?,
        };
        let Some(session) = session else {
            self.keep(tracker, &secret)?;
            return Ok(None);
        };
        let user = match tracker {
            Tracker::Hardcover => self.services.hardcover.me(&session.token).await?,
            _ => self.services.neodb.me(&session).await?,
        };
        self.connected(tracker, session, user, now_ms)?;
        Ok(Some(tracker))
    }

    /// Signs in to a tracker that doesn't need a browser for it.
    pub async fn sign_in(&self, with: SignIn, now_ms: i64) -> Result<(), LogError> {
        let _turn = self.turn.lock().await;
        let (tracker, (session, user)) = match with {
            SignIn::Literal { email, password } => {
                let literal = &self.services.literal;
                (Tracker::Literal, literal.sign_in(&email, &password).await?)
            }
            SignIn::BookOrbit { server, key } => {
                let bookorbit = self.services.bookorbit()?;
                (Tracker::BookOrbit, bookorbit.sign_in(&server, &key).await?)
            }
        };
        self.connected(tracker, session, user, now_ms)
    }

    /// Disconnects a tracker at once, then tells it when it can. What was logged there stays.
    pub async fn disconnect(&self, tracker: Tracker) {
        let session = {
            let shared = &mut *self.shared();
            shared.changed(tracker);
            let session = self.secret(tracker).session;
            self.vault.delete(tracker);
            shared.saved.accounts.remove(&tracker);
            if shared.saved.accounts.is_empty() {
                shared.saved.books.clear();
            }
            self.save(&shared.saved);
            session
        };
        let Some(session) = session else { return };
        // If this fails they can still end it on the tracker's own page.
        let _ = match tracker {
            Tracker::Hardcover => self.services.hardcover.revoke(&session).await,
            Tracker::NeoDb => self.services.neodb.revoke(&session).await,
            _ => Ok(()),
        };
    }

    /// Books on `tracker` that the book `id` may be, best first. Searches for
    /// `words` when there are any, or else for its title and author.
    pub async fn candidates(
        &self,
        tracker: Tracker,
        id: &str,
        words: Option<&str>,
        now_ms: i64,
    ) -> Result<Vec<Candidate>, LogError> {
        let book = {
            let shared = self.shared();
            let entry = shared.saved.books.get(id);
            let entry = entry.ok_or_else(|| LogError::Other("no such book".into()))?;
            entry.book.clone()
        };
        let words = match words.map(str::trim).filter(|words| !words.is_empty()) {
            Some(words) => words.to_owned(),
            None => search_words(&book.title, &book.author),
        };
        let _turn = self.turn.lock().await;
        let session = self.session(tracker, now_ms).await?;
        match tracker {
            Tracker::Hardcover => {
                let hardcover = &self.services.hardcover;
                hardcover
                    .candidates(&session.token, &words, book.length_ms)
                    .await
            }
            Tracker::Literal => {
                let literal = &self.services.literal;
                literal.candidates(&session.token, &words).await
            }
            Tracker::NeoDb => self.services.neodb.candidates(&session, &words).await,
            // It never asks which book it is.
            Tracker::BookOrbit => Ok(Vec::new()),
        }
    }

    /// Says which book on `tracker` the book `id` is, also when it was taken for another one.
    pub fn choose_match(&self, tracker: Tracker, id: &str, book: &Candidate) {
        let shared = &mut *self.shared();
        shared.picks += 1;
        let ours = shared.saved.books.get(id);
        let ours = ours.and_then(|entry| part(&entry.book.title));
        let Some(account) = shared.saved.accounts.get_mut(&tracker) else {
            return;
        };
        let found = Found {
            book: book.book_id.clone(),
            edition: book.edition_id.clone(),
            title: Some(book.title.clone()),
            whole: ours.is_some() && part(&book.title).is_none(),
        };
        account.sent.remove(id);
        account.absent.remove(id);
        account.matches.insert(id.to_owned(), Some(found));
        self.save(&shared.saved);
    }

    /// Says that `tracker` doesn't have the book `id`. The others still hear of it.
    pub fn leave_out(&self, tracker: Tracker, id: &str) {
        let shared = &mut *self.shared();
        shared.picks += 1;
        let Some(account) = shared.saved.accounts.get_mut(&tracker) else {
            return;
        };
        account.matches.insert(id.to_owned(), None);
        account.absent.insert(id.to_owned());
        self.save(&shared.saved);
    }

    /// Tells one tracker what it doesn't know yet.
    async fn tell(&self, tracker: Tracker, now_ms: i64) -> Result<(), LogError> {
        let Some(work) = self.work(tracker, now_ms)? else {
            return Ok(());
        };
        for job in &work.jobs {
            // It may have been switched off since.
            let id = &job.entry.book.id;
            if self.shared().current(tracker, &work, id).is_none() {
                continue;
            }
            let session = self.session(tracker, now_ms).await?;
            let result = self.tell_of(tracker, &session, &work, job).await;
            self.settle(tracker, &work, job, result, now_ms)?;
        }
        Ok(())
    }

    /// Tells a tracker of one book. None when it isn't clear which one it is there.
    async fn tell_of(
        &self,
        tracker: Tracker,
        session: &Session,
        work: &Work,
        job: &Job,
    ) -> Result<Option<Outcome>, LogError> {
        let entry = &job.entry;
        let services = &self.services;
        let found = match &job.found {
            Some(found) => Some(found.clone()),
            None => {
                let found = match services.find(tracker, session, &entry.book).await? {
                    Look::Found(found) => Some(found),
                    Look::Unsure => None,
                    // They may add it before they listen to it again.
                    Look::Missing => return Ok(Some(Outcome::LeftAlone)),
                };
                let matters = self.matched(tracker, work, job, found.clone());
                found.filter(|_| matters)
            }
        };
        let Some(found) = found else {
            return Ok(None);
        };
        // The end of one part is not the end of the book, and how far they are in it
        // says nothing of the whole.
        let goes_on = found.whole && !part(&entry.book.title).is_some_and(Part::is_last);
        if goes_on && !entry.started() {
            return Ok(Some(Outcome::LeftAlone));
        }
        let finished_day = entry.finished_day.as_deref();
        let want = Want {
            book: &found,
            started_day: entry.started().then_some(entry.first_day.as_str()),
            finished_day: finished_day.filter(|_| !goes_on),
            fraction: entry.fraction(),
            at_ms: entry.heard_ms,
            status: work.choices.status,
            progress: work.choices.progress && !found.whole,
            first: job.first,
        };
        let outcome = services.update(tracker, session, work.user_id, &want);
        outcome.await.map(Some)
    }

    /// What there is to tell `tracker`, if anything.
    fn work(&self, tracker: Tracker, now_ms: i64) -> Result<Option<Work>, LogError> {
        let shared = self.shared();
        let saved = &shared.saved;
        let account = saved.accounts.get(&tracker);
        let Some(account) = account.filter(|_| self.services.offers(tracker)) else {
            return Ok(None);
        };
        let jobs: Vec<_> = account
            .due(saved, now_ms)
            .map(|entry| Job {
                entry: entry.clone(),
                found: account.matches.get(&entry.book.id).cloned().flatten(),
                first: !account.told(entry).is_some_and(|sent| sent.taken),
            })
            .collect();
        if jobs.is_empty() {
            return Ok(None);
        }
        let quiet_ms = shared.quiet_until_ms[tracker as usize] - now_ms;
        if quiet_ms > 0 {
            return Err(LogError::Busy(quiet_ms.unsigned_abs().div_ceil(1000)));
        }
        Ok(Some(Work {
            jobs,
            choices: saved.choices.clone(),
            user_id: account.user_id,
            change: shared.changes[tracker as usize],
            picks: shared.picks,
        }))
    }

    /// Keeps which book it is, or that this isn't certain. False when that no longer matters.
    fn matched(&self, tracker: Tracker, work: &Work, job: &Job, found: Option<Found>) -> bool {
        let shared = &mut *self.shared();
        let id = &job.entry.book.id;
        let Some(account) = shared.current(tracker, work, id) else {
            return false;
        };
        account.matches.insert(id.clone(), found);
        self.save(&shared.saved);
        true
    }

    /// Keeps what came of telling `tracker`. An error means that the rest has to wait.
    fn settle(
        &self,
        tracker: Tracker,
        work: &Work,
        job: &Job,
        result: Result<Option<Outcome>, LogError>,
        now_ms: i64,
    ) -> Result<(), LogError> {
        let entry = &job.entry;
        let finished = entry.finished_day.is_some();
        let shared = &mut *self.shared();
        let id = &entry.book.id;
        let Some(account) = shared.current(tracker, work, id) else {
            return Ok(());
        };
        let refused = account.told(entry).map_or(0, |sent| sent.refused);
        let (over, taken, refused) = match result {
            // Listed for the listener to say which book it is.
            Ok(None) => return Ok(()),
            // With only their progress to send, they may still put it on a shelf there.
            Ok(Some(Outcome::LeftAlone)) => (finished || work.choices.status, !job.first, 0),
            Ok(Some(Outcome::Reading)) => (finished, true, 0),
            Ok(Some(Outcome::Finished)) => (true, true, 0),
            Err(error @ (LogError::Offline(_) | LogError::Busy(_))) => return Err(error),
            Err(error @ (LogError::SignedOut(_) | LogError::ReadOnly)) => {
                account.needs_sign_in = true;
                self.save(&shared.saved);
                return Err(error);
            }
            // Not worth asking the same again right away, but the next change may go through.
            Err(LogError::Rejected(_) | LogError::Other(_)) => (
                finished && refused + 1 >= MOST_TRIES,
                !job.first,
                refused + 1,
            ),
        };
        let sent = Sent {
            listen: entry.listen,
            position_ms: entry.position_ms,
            at_ms: now_ms,
            over,
            taken,
            refused,
        };
        account.sent.insert(id.clone(), sent);
        self.save(&shared.saved);
        Ok(())
    }

    /// Keeps a new sign-in, and starts from here.
    fn connected(
        &self,
        tracker: Tracker,
        session: Session,
        user: User,
        now_ms: i64,
    ) -> Result<(), LogError> {
        let secret = Secret {
            session: Some(session),
            pending: None,
        };
        let shared = &mut *self.shared();
        self.keep(tracker, &secret)?;
        shared.changed(tracker);
        let account = shared.saved.accounts.entry(tracker).or_default();
        // Signing in again as the same person carries on where it stopped.
        if account.user != user.name || account.user_id != user.id {
            *account = Account {
                user: user.name,
                user_id: user.id,
                connected_ms: now_ms,
                ..Account::default()
            };
        }
        account.needs_sign_in = false;
        self.save(&shared.saved);
        Ok(())
    }

    /// The sign-in for `tracker`, renewed when it is about to run out.
    async fn session(&self, tracker: Tracker, now_ms: i64) -> Result<Session, LogError> {
        let (change, session) = {
            let shared = self.shared();
            let change = shared.changes[tracker as usize];
            (change, self.secret(tracker).session)
        };
        let ends_soon = |session: &Session| {
            let ends_ms = session.expires_ms;
            ends_ms.is_some_and(|ends_ms| now_ms >= ends_ms - RENEW_EARLY_MS)
        };
        let renewed = match session {
            Some(session) if !ends_soon(&session) => return Ok(session),
            // The only one whose sign-ins run out.
            Some(session) => self.services.hardcover.renew(&session, now_ms).await,
            None => Err(LogError::SignedOut("no sign-in is kept".into())),
        };
        let shared = &mut *self.shared();
        if shared.changes[tracker as usize] != change {
            return Err(LogError::SignedOut("disconnected meanwhile".into()));
        }
        match renewed {
            Ok(session) => {
                // First of all, as the old one no longer works.
                let mut secret = self.secret(tracker);
                secret.session = Some(session.clone());
                self.keep(tracker, &secret)?;
                Ok(session)
            }
            Err(error) => {
                let account = shared.saved.accounts.get_mut(&tracker);
                if let (LogError::SignedOut(_), Some(account)) = (&error, account) {
                    account.needs_sign_in = true;
                    self.save(&shared.saved);
                }
                Err(error)
            }
        }
    }

    fn secret(&self, tracker: Tracker) -> Secret {
        let bytes = self.vault.load(tracker);
        bytes
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn keep(&self, tracker: Tracker, secret: &Secret) -> Result<(), LogError> {
        let bytes =
            serde_json::to_vec(secret).map_err(|error| LogError::Other(error.to_string()))?;
        self.vault.save(tracker, bytes).map_err(LogError::Other)
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the log beside the old one and swaps them, so it is never half there.
    /// If that fails it is still in memory, and the next change writes it again.
    fn save(&self, saved: &Saved) {
        let Ok(bytes) = serde_json::to_vec(saved) else {
            return;
        };
        let new = self.file.with_extension("new");
        let folder = self.file.parent().unwrap_or(Path::new("."));
        let _ = std::fs::create_dir_all(folder);
        if std::fs::write(&new, bytes).is_ok() {
            let _ = std::fs::rename(&new, &self.file);
        }
    }
}

impl Services {
    fn offers(&self, tracker: Tracker) -> bool {
        match tracker {
            Tracker::Hardcover | Tracker::Literal | Tracker::NeoDb => true,
            Tracker::BookOrbit => self.bookorbit.is_some(),
        }
    }

    fn bookorbit(&self) -> Result<&BookOrbit, LogError> {
        let bookorbit = self.bookorbit.as_ref();
        bookorbit.ok_or_else(|| LogError::Other("BookOrbit isn't offered".into()))
    }

    async fn find(
        &self,
        tracker: Tracker,
        session: &Session,
        book: &HeardBook,
    ) -> Result<Look, LogError> {
        // The number of a part can be that of an edition of the whole book.
        let unnumbered = part(&book.title).map(|_| HeardBook {
            isbn: None,
            asin: None,
            ..book.clone()
        });
        let book = unnumbered.as_ref().unwrap_or(book);
        match tracker {
            Tracker::Hardcover => self.hardcover.find(&session.token, book).await,
            Tracker::Literal => self.literal.find(&session.token, book).await,
            Tracker::NeoDb => self.neodb.find(session, book).await,
            Tracker::BookOrbit => self.bookorbit()?.find(session, book).await,
        }
    }

    async fn update(
        &self,
        tracker: Tracker,
        session: &Session,
        user_id: i64,
        want: &Want<'_>,
    ) -> Result<Outcome, LogError> {
        match tracker {
            Tracker::Hardcover => {
                let hardcover = &self.hardcover;
                hardcover.update(&session.token, user_id, want).await
            }
            Tracker::Literal => self.literal.update(&session.token, want).await,
            Tracker::NeoDb => self.neodb.update(session, want).await,
            Tracker::BookOrbit => self.bookorbit()?.update(session, want).await,
        }
    }
}

impl Shared {
    /// The account that `work` is for, unless they disconnected, made the book
    /// private or said which one it is since.
    fn current(&mut self, tracker: Tracker, work: &Work, id: &str) -> Option<&mut Account> {
        let same = self.changes[tracker as usize] == work.change && self.picks == work.picks;
        let saved = &self.saved;
        if !same || !saved.books.contains_key(id) || saved.private_books.contains(id) {
            return None;
        }
        self.saved.accounts.get_mut(&tracker)
    }

    /// `tracker` was connected or disconnected. What is under way for it no longer counts.
    fn changed(&mut self, tracker: Tracker) {
        self.changes[tracker as usize] += 1;
        self.quiet_until_ms[tracker as usize] = 0;
    }
}

impl Saved {
    fn prune(&mut self) {
        while self.books.len() > MOST_BOOKS {
            let oldest = self.books.values().min_by_key(|entry| entry.heard_ms);
            let Some(id) = oldest.map(|entry| entry.book.id.clone()) else {
                return;
            };
            self.forget(&id);
        }
    }

    /// The books a tracker was asked for, the private ones and the ones in
    /// `switched`, the one heard last first.
    fn logged_books(&self, switched: &BTreeSet<String>) -> Vec<LoggedBook> {
        let asked = self.accounts.values();
        let asked = asked.flat_map(|account| account.matches.keys());
        let ids: BTreeSet<&String> = asked
            .filter(|id| self.books.contains_key(*id))
            .chain(&self.private_books)
            .chain(switched)
            .collect();
        let mut books: Vec<_> = ids.into_iter().map(|id| (id, self.books.get(id))).collect();
        books.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.map(|entry| entry.heard_ms)));
        books
            .into_iter()
            .map(|(id, entry)| LoggedBook {
                id: id.clone(),
                heard: entry.map(|entry| entry.book.clone()),
                logged: !self.private_books.contains(id),
                on: self
                    .accounts
                    .iter()
                    .filter_map(|(&tracker, account)| account.stands(tracker, id))
                    .collect(),
            })
            .collect()
    }

    fn forget(&mut self, id: &str) {
        self.books.remove(id);
        for account in self.accounts.values_mut() {
            account.matches.remove(id);
            account.absent.remove(id);
            account.sent.remove(id);
        }
    }

    /// Whether a finished book was turned down and has more tries left.
    fn owes_finish(&self) -> bool {
        let mut books = self.books.values();
        books.any(|entry| {
            if self.private_books.contains(&entry.book.id) {
                return false;
            }
            let mut told = self
                .accounts
                .values()
                .filter_map(|account| account.told(entry));
            entry.finished_day.is_some() && told.any(|sent| sent.refused > 0 && !sent.over)
        })
    }
}

impl Entry {
    /// How far, from 0 to 1.
    fn fraction(&self) -> f64 {
        self.position_ms as f64 / self.book.length_ms.max(1) as f64
    }

    fn started(&self) -> bool {
        self.heard_ms - self.first_ms >= STARTED_AFTER_MS
            && self.position_ms.abs_diff(self.first_position_ms) >= STARTED_AFTER_MS as u64
    }
}

impl Account {
    /// What was told of this time through the book.
    fn told(&self, entry: &Entry) -> Option<&Sent> {
        let sent = self.sent.get(&entry.book.id);
        sent.filter(|sent| sent.listen == entry.listen)
    }

    /// The books there is something to tell of.
    fn due<'a>(&'a self, saved: &'a Saved, now_ms: i64) -> impl Iterator<Item = &'a Entry> {
        let books = saved.books.values();
        books.filter(move |entry| {
            !saved.private_books.contains(&entry.book.id)
                && self.is_due(entry, &saved.choices, now_ms)
        })
    }

    fn is_due(&self, entry: &Entry, choices: &Choices, now_ms: i64) -> bool {
        let unsure = matches!(self.matches.get(&entry.book.id), Some(None));
        // What was heard before they connected isn't theirs to have logged.
        let before = entry.heard_ms < self.connected_ms;
        let nothing = !choices.status && !choices.progress;
        if self.needs_sign_in || unsure || before || nothing {
            return false;
        }
        let finished = entry.finished_day.is_some();
        let Some(sent) = self.told(entry) else {
            return finished || entry.started();
        };
        let waited = now_ms.saturating_sub(sent.at_ms) >= PROGRESS_EVERY_MS;
        if sent.over || (sent.refused > 0 && !waited) {
            return false;
        }
        let least = LEAST_PROGRESS_MS.max(entry.book.length_ms / 100);
        let moved = entry.position_ms.abs_diff(sent.position_ms) >= least;
        // They let the status be sent since.
        let unsaid = choices.status && !sent.taken && waited;
        finished || unsaid || (choices.progress && moved && (entry.settled || waited))
    }

    /// How a book stands here, if it was asked for.
    fn stands(&self, tracker: Tracker, id: &str) -> Option<BookOn> {
        let found = self.matches.get(id)?;
        let standing = match found {
            Some(_) => Standing::Found,
            None if self.absent.contains(id) => Standing::Absent,
            None => Standing::Unsure,
        };
        Some(BookOn {
            tracker,
            standing,
            their_title: found.as_ref().and_then(|found| found.title.clone()),
        })
    }
}
