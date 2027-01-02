//! hardcover.app, through its public GraphQL API.
//!
//! People sign in on Hardcover's own site (OAuth with PKCE, as its docs ask of
//! apps), so no password passes through here. Hardcover keeps a "library entry"
//! per book and a "read" for each time through it. Setting an entry to Currently
//! Reading starts a read, and setting it to Read finishes it, so this only ever
//! changes the status and the progress of the read that is open.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use crate::error::LogError;
use crate::http::{accepted, graphql, unreachable};
use crate::matching::{nearest_length, plain_isbn, same_book, search_words};
use crate::model::{Candidate, HeardBook};
use crate::service::{
    Found, Look, Outcome, Pending, Session, Shelf, Step, User, Want, code, part, random, unclear,
};

/// Unabridged at hardcover.app/account/developer-apps. No secret. The addresses
/// people may be sent back to are registered there.
const CLIENT_ID: &str = "85cb8eb5-b672-42d5-b78e-02a2678fac92";
/// Their name, finding books, and reading and changing their library. Nothing else.
const SCOPE: &str = "read:me:content read:catalog read:library write:library";

const READING: i64 = 2;
const READ: i64 = 3;
const AUDIOBOOK: i64 = 2;

/// What of a library entry is asked for, with the read that is open.
const ENTRY: &str = "id status_id edition { reading_format_id pages audio_seconds } \
    user_book_reads(where: {started_at: {_is_null: false}, finished_at: {_is_null: true}}, \
    order_by: {id: desc}, limit: 1) \
    { id edition { reading_format_id pages audio_seconds } }";

pub(crate) struct Hardcover {
    http: Client,
    site: String,
    api: String,
}

impl Hardcover {
    pub(crate) fn new(http: Client, server: Option<&str>) -> Self {
        Self {
            http,
            site: server.unwrap_or("https://hardcover.app").to_owned(),
            api: server.unwrap_or("https://api.hardcover.app").to_owned(),
        }
    }

    /// Hardcover's page to sign in on, and what to keep until the person is back.
    pub(crate) fn sign_in(&self, back: String) -> Result<(String, Pending), LogError> {
        let pending = Pending {
            back,
            state: random()?,
            verifier: random()?,
            ..Pending::default()
        };
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&pending.verifier));
        let page = Url::parse_with_params(
            &format!("{}/oauth2/authorize", self.site),
            [
                ("response_type", "code"),
                ("client_id", CLIENT_ID),
                ("redirect_uri", &pending.back),
                ("scope", SCOPE),
                ("state", &pending.state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        )
        .map_err(|error| LogError::Other(error.to_string()))?;
        Ok((page.into(), pending))
    }

    /// The sign-in for the address the browser came back on. None when the
    /// listener said no.
    pub(crate) async fn came_back(
        &self,
        address: &Url,
        pending: &Pending,
        now_ms: i64,
    ) -> Result<Option<Session>, LogError> {
        if part(address, "iss").is_some_and(|from| from.trim_end_matches('/') != self.api) {
            return Err(LogError::Rejected("the answer is from elsewhere".into()));
        }
        let Some(code) = code(address, pending)? else {
            return Ok(None);
        };
        let answer = self
            .token(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &pending.back),
                ("code_verifier", &pending.verifier),
            ])
            .await?;
        answer.session(now_ms).map(Some)
    }

    /// A new sign-in for an old one. The old one stops working, so keep this first.
    pub(crate) async fn renew(&self, old: &Session, now_ms: i64) -> Result<Session, LogError> {
        let answer = self
            .token(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", old.refresh.as_deref().unwrap_or_default()),
            ])
            .await;
        match answer {
            Ok(answer) => answer.session(now_ms),
            // It never accepts it again.
            Err(LogError::Rejected(why)) => Err(LogError::SignedOut(why)),
            Err(error) => Err(error),
        }
    }

    async fn token(&self, form: &[(&str, &str)]) -> Result<TokenAnswer, LogError> {
        let response = self
            .http
            .post(format!("{}/oauth2/token", self.api))
            .form(&[form, &[("client_id", CLIENT_ID)]].concat())
            .send()
            .await
            .map_err(unreachable)?;
        accepted(response).await?.json().await.map_err(unreachable)
    }

    /// Tells Hardcover the sign-in is over, so it stops listing the app as connected.
    pub(crate) async fn revoke(&self, session: &Session) -> Result<(), LogError> {
        let response = self
            .http
            .post(format!("{}/oauth2/revoke", self.api))
            .form(&[
                ("token", session.refresh.as_deref().unwrap_or_default()),
                ("token_type_hint", "refresh_token"),
                ("client_id", CLIENT_ID),
            ])
            .send()
            .await
            .map_err(unreachable)?;
        accepted(response).await.map(drop)
    }

    /// Who signed in.
    pub(crate) async fn me(&self, token: &str) -> Result<User, LogError> {
        let data = self
            .ask(token, "query Me { me { id username } }", json!({}))
            .await?;
        // One person, but as a list.
        let me = data["me"].get(0).unwrap_or(&data["me"]);
        let id = me["id"].as_i64().ok_or_else(|| unclear("me"))?;
        let name = me["username"].as_str().unwrap_or("you").to_owned();
        Ok(User { id, name })
    }

    /// The book this is on Hardcover, when that is certain.
    pub(crate) async fn find(&self, token: &str, book: &HeardBook) -> Result<Look, LogError> {
        if let Some(found) = self.find_by_number(token, book).await? {
            return Ok(Look::Found(found));
        }
        let hits = self
            .search(token, &search_words(&book.title, &book.author))
            .await?;
        let ours = (book.title.as_str(), book.author.as_str());
        let Some(hit) = hits
            .iter()
            .find(|hit| same_book(ours, (&hit.title, hit.subtitle.as_deref()), &hit.authors))
        else {
            return Ok(Look::Unsure);
        };
        let edition = self.audiobook(token, hit.id, book.length_ms).await?;
        Ok(Look::Found(Found {
            book: hit.id.to_string(),
            edition: edition.map(|(id, _)| id.to_string()),
            title: Some(hit.title.clone()),
            whole: false,
        }))
    }

    /// Finds the very edition by its ISBN, or by Audible's id.
    async fn find_by_number(
        &self,
        token: &str,
        book: &HeardBook,
    ) -> Result<Option<Found>, LogError> {
        let mut numbers = Vec::new();
        if let Some(asin) = &book.asin {
            numbers.push(json!({ "asin": { "_eq": asin } }));
        }
        if let Some(isbn) = book.isbn.as_deref().and_then(plain_isbn) {
            let field = if isbn.len() == 13 {
                "isbn_13"
            } else {
                "isbn_10"
            };
            numbers.push(json!({ field: { "_eq": isbn } }));
        }
        if numbers.is_empty() {
            return Ok(None);
        }
        let data = self
            .ask(
                token,
                "query Editions($where: editions_bool_exp!) { editions(where: $where, limit: 10) \
                 { id book_id reading_format_id book { title canonical_id } } }",
                json!({ "where": { "_or": numbers } }),
            )
            .await?;
        let editions = data["editions"].as_array().map_or(&[][..], Vec::as_slice);
        let found = editions
            .iter()
            .find(|edition| edition["reading_format_id"] == AUDIOBOOK)
            .or(editions.first());
        Ok(found.and_then(|edition| {
            // A book that was merged into another one goes by that one's id.
            let merged = edition["book"]["canonical_id"].as_i64();
            Some(Found {
                book: merged.or(edition["book_id"].as_i64())?.to_string(),
                edition: match merged {
                    Some(_) => None,
                    None => Some(edition["id"].as_i64()?.to_string()),
                },
                title: edition["book"]["title"].as_str().map(str::to_owned),
                whole: false,
            })
        }))
    }

    /// Books that may be it, best first.
    pub(crate) async fn candidates(
        &self,
        token: &str,
        words: &str,
        length_ms: u64,
    ) -> Result<Vec<Candidate>, LogError> {
        let mut found = Vec::new();
        for hit in self.search(token, words).await? {
            let edition = self.audiobook(token, hit.id, length_ms).await?;
            found.push(Candidate {
                book_id: hit.id.to_string(),
                edition_id: edition.map(|(id, _)| id.to_string()),
                title: hit.title,
                author: hit.authors.join(", "),
                audio_seconds: edition.map(|(_, seconds)| seconds),
                pages: hit.pages,
            });
        }
        Ok(found)
    }

    async fn search(&self, token: &str, words: &str) -> Result<Vec<Hit>, LogError> {
        let data = self
            .ask(
                token,
                "query Search($words: String!) \
                 { search(query: $words, query_type: \"Book\", per_page: 5, page: 1) { error results } }",
                json!({ "words": words }),
            )
            .await?;
        let search = &data["search"];
        if let Some(error) = search["error"].as_str() {
            return Err(LogError::Rejected(error.to_owned()));
        }
        let hits = search["results"]["hits"].as_array();
        Ok(hits
            .into_iter()
            .flatten()
            .filter_map(|hit| Hit::read(&hit["document"]))
            .collect())
    }

    /// The audiobook edition nearest in length, with its seconds.
    async fn audiobook(
        &self,
        token: &str,
        book_id: i64,
        length_ms: u64,
    ) -> Result<Option<(i64, u64)>, LogError> {
        let data = self
            .ask(
                token,
                "query Audiobooks($book: Int!) { editions(where: {book_id: {_eq: $book}, \
                 reading_format_id: {_eq: 2}, audio_seconds: {_is_null: false}}, limit: 100) \
                 { id audio_seconds } }",
                json!({ "book": book_id }),
            )
            .await?;
        let editions = data["editions"].as_array().into_iter().flatten();
        let editions = editions.filter_map(|edition| {
            Some((edition["id"].as_i64()?, edition["audio_seconds"].as_u64()?))
        });
        Ok(nearest_length(editions, length_ms, |(_, seconds)| {
            Some(*seconds)
        }))
    }

    /// Makes Hardcover say what is wanted, unless the listener's own entry already says more.
    pub(crate) async fn update(
        &self,
        token: &str,
        user_id: i64,
        want: &Want<'_>,
    ) -> Result<Outcome, LogError> {
        let entry = self.entry(token, user_id, number(&want.book.book)?).await?;
        let shelf = match entry.as_ref().and_then(|entry| entry["status_id"].as_i64()) {
            Some(READING) => Shelf::Reading,
            Some(READ) => Shelf::Finished,
            _ => Shelf::Other,
        };
        let entry = match want.step(shelf) {
            Step::LeaveAlone => return Ok(Outcome::LeftAlone),
            Step::Finish => {
                let mut change = json!({
                    "status_id": READ, "user_date": want.finished_day, "action_at": want.when()?,
                });
                if let (None, Some(day)) = (&entry, want.started_day) {
                    change["user_start_date"] = day.into();
                }
                self.set(token, entry.as_ref(), want.book, change).await?;
                return Ok(Outcome::Finished);
            }
            Step::Start => {
                let change = json!({
                    "status_id": READING, "user_start_date": want.started_day, "action_at": want.when()?,
                });
                Some(self.set(token, entry.as_ref(), want.book, change).await?)
            }
            Step::Move => entry,
        };
        if let Some(entry) = entry.filter(|_| want.progress) {
            self.set_progress(token, &entry, want).await?;
        }
        Ok(Outcome::Reading)
    }

    async fn entry(
        &self,
        token: &str,
        user_id: i64,
        book_id: i64,
    ) -> Result<Option<Value>, LogError> {
        let mut data = self
            .ask(
                token,
                &format!(
                    "query Entry($user: Int!, $book: Int!) {{ user_books(where: \
                     {{user_id: {{_eq: $user}}, book_id: {{_eq: $book}}}}, limit: 1) {{ {ENTRY} }} }}"
                ),
                json!({ "user": user_id, "book": book_id }),
            )
            .await?;
        Ok(data["user_books"].get_mut(0).map(Value::take))
    }

    /// Changes the library entry, or adds the book to the library with it.
    async fn set(
        &self,
        token: &str,
        entry: Option<&Value>,
        book: &Found,
        mut change: Value,
    ) -> Result<Value, LogError> {
        let (name, query, variables) = match entry {
            Some(entry) => (
                "update_user_book",
                format!(
                    "mutation Change($id: Int!, $object: UserBookUpdateInput!) \
                     {{ update_user_book(id: $id, object: $object) {{ error user_book {{ {ENTRY} }} }} }}"
                ),
                json!({ "id": entry["id"], "object": change }),
            ),
            None => {
                change["book_id"] = number(&book.book)?.into();
                if let Some(edition) = &book.edition {
                    change["edition_id"] = number(edition)?.into();
                }
                (
                    "insert_user_book",
                    format!(
                        "mutation Add($object: UserBookCreateInput!) \
                         {{ insert_user_book(object: $object) {{ error user_book {{ {ENTRY} }} }} }}"
                    ),
                    json!({ "object": change }),
                )
            }
        };
        let mut data = self.ask(token, &query, variables).await?;
        let answer = done(&mut data, name)?;
        Ok(answer["user_book"].take())
    }

    /// Moves the read that is open. Short of the end, as reaching it would finish the book.
    async fn set_progress(
        &self,
        token: &str,
        entry: &Value,
        want: &Want<'_>,
    ) -> Result<(), LogError> {
        let read = &entry["user_book_reads"][0];
        let Some(id) = read["id"].as_i64() else {
            return Ok(());
        };
        let edition = [&read["edition"], &entry["edition"]]
            .into_iter()
            .find(|edition| edition.is_object());
        let Some(edition) = edition else {
            return Ok(());
        };
        let (field, total) = if edition["reading_format_id"] == AUDIOBOOK {
            ("progress_seconds", &edition["audio_seconds"])
        } else {
            ("progress_pages", &edition["pages"])
        };
        let Some(total) = total.as_u64().filter(|total| *total > 1) else {
            return Ok(());
        };
        let position = ((want.fraction * total as f64).floor() as u64).min(total - 1);
        if position == 0 {
            return Ok(());
        }
        let mut data = self
            .ask(
                token,
                "mutation Progress($id: Int!, $object: DatesReadInput!) \
                 { update_user_book_read(id: $id, object: $object) { error id } }",
                json!({ "id": id, "object": { field: position, "action_at": want.when()? } }),
            )
            .await?;
        done(&mut data, "update_user_book_read").map(drop)
    }

    async fn ask(&self, token: &str, query: &str, variables: Value) -> Result<Value, LogError> {
        let address = format!("{}/v1/graphql", self.api);
        graphql(&self.http, &address, Some(token), query, variables).await
    }
}

/// A book in the results of a search.
struct Hit {
    id: i64,
    title: String,
    subtitle: Option<String>,
    authors: Vec<String>,
    pages: Option<u64>,
}

impl Hit {
    fn read(document: &Value) -> Option<Self> {
        let id = &document["id"];
        let authors = document["author_names"].as_array();
        Some(Self {
            // The search engine keeps ids as text.
            id: id.as_i64().or_else(|| id.as_str()?.parse().ok())?,
            title: document["title"].as_str()?.to_owned(),
            subtitle: document["subtitle"].as_str().map(str::to_owned),
            authors: authors
                .into_iter()
                .flatten()
                .filter_map(|name| Some(name.as_str()?.to_owned()))
                .collect(),
            pages: document["pages"].as_u64(),
        })
    }
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

impl TokenAnswer {
    fn session(self, now_ms: i64) -> Result<Session, LogError> {
        Ok(Session {
            token: self.access_token,
            refresh: Some(self.refresh_token.ok_or_else(|| unclear("tokens"))?),
            expires_ms: Some(now_ms + self.expires_in.unwrap_or(24 * 60 * 60).max(0) * 1000),
            ..Session::default()
        })
    }
}

/// What the action `name` answered. It says so in the answer when it failed.
fn done<'a>(data: &'a mut Value, name: &str) -> Result<&'a mut Value, LogError> {
    let answer = data.get_mut(name).filter(|answer| answer.is_object());
    let answer = answer.ok_or_else(|| unclear(name))?;
    match answer["error"].as_str() {
        Some(error) => Err(LogError::Rejected(error.to_owned())),
        None => Ok(answer),
    }
}

fn number(id: &str) -> Result<i64, LogError> {
    id.parse().map_err(|_| unclear("ids"))
}
