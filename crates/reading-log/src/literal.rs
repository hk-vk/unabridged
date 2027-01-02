//! literal.club, through its public GraphQL API.
//!
//! Its docs describe one way to sign in: with an email address and a password,
//! which come back as a token. The password goes straight there and isn't kept.
//! The app doesn't offer Literal until they agree to that, see
//! [`Config::literal`](crate::Config::literal).

use reqwest::Client;
use serde_json::{Value, json};

use crate::error::LogError;
use crate::http::graphql;
use crate::matching::{plain_isbn, same_book, search_words};
use crate::model::{Candidate, HeardBook};
use crate::service::{Found, Look, Outcome, Session, Shelf, Step, User, Want};

const BOOK: &str = "id title subtitle pageCount authors { name }";

pub(crate) struct Literal {
    http: Client,
    address: String,
}

impl Literal {
    pub(crate) fn new(http: Client, server: Option<&str>) -> Self {
        Self {
            http,
            address: format!("{}/graphql/", server.unwrap_or("https://literal.club")),
        }
    }

    /// Signs in, and says who that is.
    pub(crate) async fn sign_in(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(Session, User), LogError> {
        let query = format!(
            "mutation {{ login(email: {}, password: {}) {{ token profile {{ handle name }} }} }}",
            text(email),
            text(password)
        );
        let data = match graphql(&self.http, &self.address, None, &query, json!({})).await {
            // The reason could quote what was typed.
            Err(LogError::Rejected(_) | LogError::SignedOut(_)) => {
                return Err(LogError::SignedOut("wrong email or password".into()));
            }
            answer => answer?,
        };
        let login = &data["login"];
        let token = login["token"].as_str().filter(|token| !token.is_empty());
        let token = token.ok_or_else(|| LogError::SignedOut("no token".into()))?;
        let name = [&login["profile"]["handle"], &login["profile"]["name"]]
            .into_iter()
            .find_map(Value::as_str);
        let session = Session {
            token: token.to_owned(),
            ..Session::default()
        };
        let name = name.unwrap_or("you").to_owned();
        Ok((session, User { id: 0, name }))
    }

    /// The book this is on Literal, when that is certain.
    pub(crate) async fn find(&self, token: &str, book: &HeardBook) -> Result<Look, LogError> {
        if let Some(isbn) = book.isbn.as_deref().and_then(plain_isbn) {
            let query = format!(
                "query {{ bookByIsbn(isbn: {}) {{ id title }} }}",
                text(&isbn)
            );
            match self.ask(token, &query).await {
                Ok(data) => {
                    if let Some(found) = found(&data["bookByIsbn"]) {
                        return Ok(Look::Found(found));
                    }
                }
                // It doesn't have that edition.
                Err(LogError::Rejected(_)) => {}
                Err(error) => return Err(error),
            }
        }
        let books = self
            .search(token, &search_words(&book.title, &book.author))
            .await?;
        let ours = (book.title.as_str(), book.author.as_str());
        let same = books.iter().find(|book| {
            let title = book["title"].as_str().unwrap_or_default();
            same_book(ours, (title, book["subtitle"].as_str()), &authors(book))
        });
        Ok(Look::sure(same.and_then(found)))
    }

    /// Books that may be it, best first.
    pub(crate) async fn candidates(
        &self,
        token: &str,
        words: &str,
    ) -> Result<Vec<Candidate>, LogError> {
        let found = self.search(token, words).await?;
        Ok(found
            .iter()
            .take(5)
            .filter_map(|book| {
                Some(Candidate {
                    book_id: book["id"].as_str()?.to_owned(),
                    edition_id: None,
                    title: book["title"].as_str()?.to_owned(),
                    author: authors(book).join(", "),
                    audio_seconds: None,
                    pages: book["pageCount"].as_u64(),
                })
            })
            .collect())
    }

    async fn search(&self, token: &str, words: &str) -> Result<Vec<Value>, LogError> {
        let query = format!(
            "query {{ searchBookV2(query: {}) {{ {BOOK} }} }}",
            text(words)
        );
        let mut data = self.ask(token, &query).await?;
        Ok(match data["searchBookV2"].take() {
            Value::Array(found) => found,
            _ => Vec::new(),
        })
    }

    /// Makes Literal say what is wanted, unless the person already marked the book as finished.
    pub(crate) async fn update(&self, token: &str, want: &Want<'_>) -> Result<Outcome, LogError> {
        let states = self
            .ask(token, "query { myReadingStates { status bookId } }")
            .await?;
        let states = states["myReadingStates"].as_array().into_iter().flatten();
        let id = want.book.book.as_str();
        let status = states
            .filter(|state| state["bookId"] == id)
            .find_map(|state| state["status"].as_str());
        let shelf = match status {
            Some("IS_READING") => Shelf::Reading,
            Some("FINISHED") => Shelf::Finished,
            _ => Shelf::Other,
        };
        match want.step(shelf) {
            Step::LeaveAlone => return Ok(Outcome::LeftAlone),
            Step::Finish => {
                self.set_status(token, id, "FINISHED").await?;
                return Ok(Outcome::Finished);
            }
            Step::Start => self.set_status(token, id, "IS_READING").await?,
            Step::Move => {}
        }
        let percent = want.percent();
        if want.progress && percent > 0 {
            // Its docs write "percent", but its server only knows "Percent".
            let query = format!(
                "mutation {{ updateReadingProgress(bookId: {}, progress: {percent}, \
                 capacity: 100, unit: Percent) {{ id }} }}",
                text(id)
            );
            self.ask(token, &query).await?;
        }
        Ok(Outcome::Reading)
    }

    async fn set_status(&self, token: &str, book_id: &str, status: &str) -> Result<(), LogError> {
        let query = format!(
            "mutation {{ updateReadingState(bookId: {}, readingStatus: {status}) {{ id status }} }}",
            text(book_id)
        );
        self.ask(token, &query).await.map(drop)
    }

    async fn ask(&self, token: &str, query: &str) -> Result<Value, LogError> {
        graphql(&self.http, &self.address, Some(token), query, json!({})).await
    }
}

fn found(book: &Value) -> Option<Found> {
    Some(Found {
        book: book["id"].as_str()?.to_owned(),
        edition: None,
        title: book["title"].as_str().map(str::to_owned),
        whole: false,
    })
}

fn authors(book: &Value) -> Vec<String> {
    let authors = book["authors"].as_array().into_iter().flatten();
    authors
        .filter_map(|author| Some(author["name"].as_str()?.to_owned()))
        .collect()
}

/// `value` as a GraphQL string. Literal's docs don't name the types that
/// variables need, and GraphQL writes strings as JSON does.
fn text(value: &str) -> String {
    Value::from(value).to_string()
}
