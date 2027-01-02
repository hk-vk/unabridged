//! NeoDB, a free tracker that runs on many servers, through its public API.
//!
//! The app introduces itself to the listener's server, as NeoDB's docs ask, and
//! they sign in on that server's own page. NeoDB calls an entry a "mark".
//! Changing one replaces all of it, so the listener's own comment, rating and
//! tags are read first and sent back as they were.

use reqwest::{Client, Method, RequestBuilder};
use serde_json::{Value, json};
use url::Url;

use crate::error::LogError;
use crate::http::{Answer, body, call};
use crate::matching::{plain_isbn, same_book, search_words};
use crate::model::{Candidate, HeardBook};
use crate::service::{
    Found, Look, Outcome, Pending, Session, Shelf, Step, User, Want, code, random, server, unclear,
};

/// Where a server sends people back to.
pub(crate) const REDIRECT: &str = "unabridged://neodb/callback";
const SCOPE: &str = "read write";

pub(crate) struct NeoDb {
    http: Client,
}

impl NeoDb {
    pub(crate) fn new(http: Client) -> Self {
        Self { http }
    }

    /// The server's page to sign in on, and what to keep until the listener is back.
    pub(crate) async fn sign_in(&self, typed: &str) -> Result<(String, Pending), LogError> {
        let server = server(typed)?;
        let app = self.http.post(format!("{server}/api/v1/apps")).form(&[
            ("client_name", "Unabridged"),
            ("redirect_uris", REDIRECT),
            ("scopes", SCOPE),
            ("website", "https://unabridged.cc"),
        ]);
        let app = body(app).await?;
        let known = |name: &str| {
            let value = app[name].as_str().filter(|value| !value.is_empty());
            value.map(str::to_owned).ok_or_else(|| unclear(name))
        };
        let pending = Pending {
            state: random()?,
            client_id: known("client_id")?,
            client_secret: known("client_secret")?,
            server,
            ..Pending::default()
        };
        let page = Url::parse_with_params(
            &format!("{}/oauth/authorize", pending.server),
            [
                ("response_type", "code"),
                ("client_id", &pending.client_id),
                ("redirect_uri", REDIRECT),
                ("scope", SCOPE),
                ("state", &pending.state),
            ],
        );
        let page = page.map_err(|error| LogError::Other(error.to_string()))?;
        Ok((page.into(), pending))
    }

    /// The sign-in for the address the browser came back on. None when the
    /// listener said no.
    pub(crate) async fn came_back(
        &self,
        address: &Url,
        pending: &Pending,
    ) -> Result<Option<Session>, LogError> {
        let Some(code) = code(address, pending)? else {
            return Ok(None);
        };
        let request = self
            .http
            .post(format!("{}/oauth/token", pending.server))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", REDIRECT),
                ("client_id", &pending.client_id),
                ("client_secret", &pending.client_secret),
            ]);
        let answer = body(request).await?;
        let token = answer["access_token"].as_str();
        Ok(Some(Session {
            token: token.ok_or_else(|| unclear("token"))?.to_owned(),
            server: pending.server.clone(),
            client_id: pending.client_id.clone(),
            client_secret: pending.client_secret.clone(),
            ..Session::default()
        }))
    }

    pub(crate) async fn revoke(&self, session: &Session) -> Result<(), LogError> {
        let request = self
            .http
            .post(format!("{}/oauth/revoke", session.server))
            .form(&[
                ("token", &session.token),
                ("client_id", &session.client_id),
                ("client_secret", &session.client_secret),
            ]);
        call(request).await.map(drop)
    }

    /// Who signed in, with their server, as there are many.
    pub(crate) async fn me(&self, session: &Session) -> Result<User, LogError> {
        let me = body(self.ask(session, Method::GET, "/api/me")?).await?;
        let name = me["username"].as_str().ok_or_else(|| unclear("me"))?;
        let server = session.server.split("://").last().unwrap_or_default();
        Ok(User {
            id: 0,
            name: format!("{name}@{server}"),
        })
    }

    /// The book this is on NeoDB, when that is certain.
    pub(crate) async fn find(&self, session: &Session, book: &HeardBook) -> Result<Look, LogError> {
        if let Some(isbn) = book.isbn.as_deref().and_then(plain_isbn) {
            let books = self.search(session, &isbn).await?;
            let same = books.iter().find(|book| book["isbn"] == isbn.as_str());
            if let Some(found) = same.and_then(found) {
                return Ok(Look::Found(found));
            }
        }
        let books = self
            .search(session, &search_words(&book.title, &book.author))
            .await?;
        let ours = (book.title.as_str(), book.author.as_str());
        let same = |book: &&Value| {
            let title = book["title"].as_str().unwrap_or_default();
            same_book(ours, (title, book["subtitle"].as_str()), &authors(book))
        };
        let audiobook = |book: &&Value| book["format"] == "audiobook";
        let best = books.iter().filter(same).find(audiobook);
        let best = best.or_else(|| books.iter().find(same));
        Ok(Look::sure(best.and_then(found)))
    }

    /// Books that may be it, best first.
    pub(crate) async fn candidates(
        &self,
        session: &Session,
        words: &str,
    ) -> Result<Vec<Candidate>, LogError> {
        let books = self.search(session, words).await?;
        let candidate = |book: &Value| {
            Some(Candidate {
                book_id: book["uuid"].as_str()?.to_owned(),
                edition_id: None,
                title: book["title"].as_str()?.to_owned(),
                author: authors(book).join(", "),
                audio_seconds: None,
                // Text on some editions.
                pages: book["pages"]
                    .as_u64()
                    .or_else(|| book["pages"].as_str()?.parse().ok()),
            })
        };
        Ok(books.iter().filter_map(candidate).take(5).collect())
    }

    async fn search(&self, session: &Session, words: &str) -> Result<Vec<Value>, LogError> {
        // Longer ones find nothing.
        let words: String = words.chars().take(100).collect();
        let request = self
            .ask(session, Method::GET, "/api/catalog/search")?
            .query(&[("query", words.as_str()), ("category", "book")]);
        Ok(match body(request).await?["data"].take() {
            Value::Array(books) => books,
            _ => Vec::new(),
        })
    }

    /// Makes NeoDB say what is wanted, unless the listener's own mark already says more.
    pub(crate) async fn update(
        &self,
        session: &Session,
        want: &Want<'_>,
    ) -> Result<Outcome, LogError> {
        let mut book = want.book.book.clone();
        let mut mark = self.mark(session, &book).await?;
        if let Answer::Moved(address) = &mark {
            // Two entries for the same book became one.
            let name = address.trim_end_matches('/').rsplit('/').next();
            book = name.unwrap_or_default().to_owned();
            mark = self.mark(session, &book).await?;
        }
        let mark = match mark {
            Answer::Body(mark) => Some(mark),
            Answer::Missing => None,
            Answer::Moved(_) => return Err(unclear("a book that moved")),
        };
        let shelf = match mark.as_ref().and_then(|mark| mark["shelf_type"].as_str()) {
            Some("progress") => Shelf::Reading,
            Some("complete") => Shelf::Finished,
            _ => Shelf::Other,
        };
        match want.step(shelf) {
            Step::LeaveAlone => return Ok(Outcome::LeftAlone),
            Step::Finish => {
                self.set(session, &book, mark, "complete", want).await?;
                return Ok(Outcome::Finished);
            }
            Step::Start => self.set(session, &book, mark, "progress", want).await?,
            Step::Move => {}
        }
        let percent = want.percent();
        if want.progress && percent > 0 {
            let path = format!("/api/me/shelf/item/{book}/progress");
            let request = self
                .ask(session, Method::POST, &path)?
                .json(&json!({ "type": "percentage", "value": percent.to_string() }));
            body(request).await?;
        }
        Ok(Outcome::Reading)
    }

    async fn mark(&self, session: &Session, book: &str) -> Result<Answer, LogError> {
        let path = format!("/api/me/shelf/item/{book}");
        call(self.ask(session, Method::GET, &path)?).await
    }

    async fn set(
        &self,
        session: &Session,
        book: &str,
        mark: Option<Value>,
        shelf: &str,
        want: &Want<'_>,
    ) -> Result<(), LogError> {
        let mut change = json!({
            "shelf_type": shelf,
            "created_time": want.when()?,
            // Their followers elsewhere don't need to hear of it from an app.
            "post_to_fediverse": false,
        });
        match mark {
            Some(mark) => {
                change["visibility"] = mark["visibility"].clone();
                change["comment_text"] = mark["comment_text"].as_str().unwrap_or_default().into();
                change["rating_grade"] = mark["rating_grade"].as_u64().unwrap_or(0).into();
                change["tags"] = mark["tags"].as_array().cloned().unwrap_or_default().into();
            }
            None => {
                // Whoever they chose to show new marks to. Only themselves, if that isn't clear.
                let theirs = self.ask(session, Method::GET, "/api/me/preference")?;
                let theirs = body(theirs).await?;
                let shown_to = theirs["default_visibility"].as_u64().unwrap_or(2);
                change["visibility"] = shown_to.min(2).into();
            }
        }
        let path = format!("/api/me/shelf/item/{book}");
        let request = self.ask(session, Method::POST, &path)?.json(&change);
        body(request).await.map(drop)
    }

    fn ask(
        &self,
        session: &Session,
        method: Method,
        path: &str,
    ) -> Result<RequestBuilder, LogError> {
        let address = Url::parse(&format!("{}{path}", session.server))
            .map_err(|_| LogError::Rejected("not an address".into()))?;
        Ok(self
            .http
            .request(method, address)
            .bearer_auth(&session.token))
    }
}

fn found(book: &Value) -> Option<Found> {
    Some(Found {
        book: book["uuid"].as_str()?.to_owned(),
        edition: None,
        title: book["title"].as_str().map(str::to_owned),
        whole: false,
    })
}

fn authors(book: &Value) -> Vec<String> {
    let authors = book["author"].as_array().into_iter().flatten();
    authors
        .filter_map(|name| Some(name.as_str()?.to_owned()))
        .collect()
}
