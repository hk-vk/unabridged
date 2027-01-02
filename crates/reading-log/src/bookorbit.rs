//! BookOrbit, a library people run on their own server, through its API.
//!
//! The listener makes an API key in BookOrbit and gives it to the app, as its
//! docs/API_KEYS.md describes. BookOrbit only knows the books in the listener's
//! own library, so a book that isn't there is no reason to ask about it.

use reqwest::{Client, Method, RequestBuilder};
use serde_json::{Value, json};
use url::Url;

use crate::error::LogError;
use crate::http::{Answer, body, call};
use crate::matching::{main_words, same_book};
use crate::model::HeardBook;
use crate::service::{Found, Look, Outcome, Session, Shelf, Step, User, Want, server, unclear};

/// How far short of the end a book that isn't finished stays, as the end finishes it.
const BEFORE_THE_END_MS: u64 = 1000;

pub(crate) struct BookOrbit {
    http: Client,
}

impl BookOrbit {
    pub(crate) fn new(http: Client) -> Self {
        Self { http }
    }

    /// Checks the key, and says whose it is.
    pub(crate) async fn sign_in(
        &self,
        typed: &str,
        key: &str,
    ) -> Result<(Session, User), LogError> {
        let session = Session {
            token: key.trim().to_owned(),
            server: server(typed)?,
            ..Session::default()
        };
        let me = body(self.ask(&session, Method::GET, "auth/me")?).await?;
        let id = me["id"].as_i64().ok_or_else(|| unclear("me"))?;
        let name = [&me["name"], &me["username"]]
            .into_iter()
            .filter_map(Value::as_str)
            .find(|name| !name.is_empty());
        // No book has this number. A key that may only read is turned away before that matters.
        let nothing = self.ask(&session, Method::PATCH, "books/0/status")?;
        if let Err(LogError::ReadOnly) = call(nothing.json(&json!({}))).await {
            return Err(LogError::ReadOnly);
        }
        let name = name.unwrap_or("you").to_owned();
        Ok((session, User { id, name }))
    }

    /// The book this is in the listener's library, if it is there.
    pub(crate) async fn find(&self, session: &Session, book: &HeardBook) -> Result<Look, LogError> {
        // It looks for these words as they are, in titles.
        let request = self
            .ask(session, Method::GET, "books/search")?
            .query(&[("q", main_words(&book.title).as_str()), ("limit", "20")]);
        let books = body(request).await?;
        let books = books.as_array().map_or(&[][..], Vec::as_slice);
        let ours = (book.title.as_str(), book.author.as_str());
        let same: Vec<_> = books
            .iter()
            .filter(|book| {
                let title = book["title"].as_str().unwrap_or_default();
                same_book(ours, (title, None), &authors(book))
            })
            .collect();
        // The audiobook, when they have it as an ebook too.
        let audiobook = same.iter().find(|book| has_audio(book));
        let best = audiobook.or(same.first());
        let found = best.and_then(|book| {
            Some(Found {
                book: book["id"].as_i64()?.to_string(),
                edition: None,
                title: book["title"].as_str().map(str::to_owned),
                whole: false,
            })
        });
        Ok(found.map_or(Look::Missing, Look::Found))
    }

    /// Makes BookOrbit say what is wanted, unless the listener already set it to more.
    pub(crate) async fn update(
        &self,
        session: &Session,
        want: &Want<'_>,
    ) -> Result<Outcome, LogError> {
        let id = &want.book.book;
        let book = self.ask(session, Method::GET, &format!("books/{id}"))?;
        let Answer::Body(book) = call(book).await? else {
            // They took it out of their library.
            return Ok(Outcome::LeftAlone);
        };
        let status = book["readStatus"]["status"].as_str();
        let shelf = match status {
            Some("reading" | "rereading") => Shelf::Reading,
            Some("read" | "skimmed") => Shelf::Finished,
            _ => Shelf::Other,
        };
        match want.step(shelf) {
            Step::LeaveAlone => return Ok(Outcome::LeftAlone),
            Step::Finish => {
                let mut change = json!({ "status": "read", "finishedAt": want.finished_day });
                if let (Shelf::Other, Some(day)) = (shelf, want.started_day) {
                    change["startedAt"] = day.into();
                }
                self.set_status(session, id, &change).await?;
                return Ok(Outcome::Finished);
            }
            Step::Start => {
                let again = shelf == Shelf::Finished;
                let status = if again { "rereading" } else { "reading" };
                let change = json!({ "status": status, "startedAt": want.started_day });
                self.set_status(session, id, &change).await?;
            }
            Step::Move => {}
        }
        if want.progress {
            self.set_position(session, id, want).await?;
        }
        Ok(Outcome::Reading)
    }

    async fn set_status(
        &self,
        session: &Session,
        id: &str,
        change: &Value,
    ) -> Result<(), LogError> {
        let request = self.ask(session, Method::PATCH, &format!("books/{id}/status"))?;
        body(request.json(change)).await.map(drop)
    }

    /// Moves the place its own player goes on from. Only for audiobooks, as a
    /// place in the audio says too little about one in the text.
    async fn set_position(
        &self,
        session: &Session,
        id: &str,
        want: &Want<'_>,
    ) -> Result<(), LogError> {
        let path = format!("audiobooks/{id}/manifest");
        let Answer::Body(manifest) = call(self.ask(session, Method::GET, &path)?).await? else {
            return Ok(());
        };
        let path = format!("audiobooks/{id}/playback-state");
        let state = body(self.ask(session, Method::GET, &path)?).await?;
        let theirs = state["capturedAt"].as_str();
        let theirs = theirs.and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok());
        if theirs.is_some_and(|at| at.timestamp_millis() >= want.at_ms) {
            // They listened there since.
            return Ok(());
        }
        let Some((file, position_ms)) = place(&manifest, want.fraction) else {
            return Ok(());
        };
        let change = json!({
            "assetId": file,
            "positionMs": position_ms,
            "capturedAt": want.when()?,
            "operationId": operation_id()?,
            "baseRevision": state["revision"].as_u64().unwrap_or(0),
            "manifestRevision": manifest["revision"],
        });
        let request = self.ask(session, Method::PUT, &path)?.json(&change);
        body(request).await.map(drop)
    }

    fn ask(
        &self,
        session: &Session,
        method: Method,
        path: &str,
    ) -> Result<RequestBuilder, LogError> {
        let address = Url::parse(&format!("{}/api/v1/{path}", session.server))
            .map_err(|_| LogError::Rejected("not an address".into()))?;
        Ok(self
            .http
            .request(method, address)
            .bearer_auth(&session.token))
    }
}

/// The file and the place in it that is `fraction` through the book.
fn place(manifest: &Value, fraction: f64) -> Option<(&str, u64)> {
    let files: Option<Vec<_>> = manifest["assets"]
        .as_array()?
        .iter()
        .map(|file| Some((file["assetId"].as_str()?, file["durationMs"].as_u64()?)))
        .collect();
    let files = files?;
    let total: u64 = files.iter().map(|(_, length)| length).sum();
    let mut left = ((fraction * total as f64) as u64).min(total.checked_sub(BEFORE_THE_END_MS)?);
    for (file, length) in files {
        if left < length {
            return Some((file, left));
        }
        left -= length;
    }
    None
}

fn has_audio(book: &Value) -> bool {
    let formats = book["formats"].as_array().into_iter().flatten();
    formats.filter_map(Value::as_str).any(|format| {
        matches!(
            format,
            "m4b" | "m4a" | "mp3" | "opus" | "ogg" | "flac" | "aac"
        )
    })
}

fn authors(book: &Value) -> Vec<String> {
    let authors = book["authors"].as_array().into_iter().flatten();
    authors
        .filter_map(|name| Some(name.as_str()?.to_owned()))
        .collect()
}

/// A random UUID, by which BookOrbit tells a repeated request.
fn operation_id() -> Result<String, LogError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| LogError::Other(error.to_string()))?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    Ok([
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_across_files() {
        let manifest = json!({ "assets": [
            { "assetId": "one", "durationMs": 60_000 },
            { "assetId": "two", "durationMs": 40_000 },
        ]});
        assert_eq!(place(&manifest, 0.), Some(("one", 0)));
        assert_eq!(place(&manifest, 0.5), Some(("one", 50_000)));
        assert_eq!(place(&manifest, 0.75), Some(("two", 15_000)));
        assert_eq!(place(&manifest, 1.), Some(("two", 39_000)));
        // Without every length there is no telling.
        let unknown = json!({ "assets": [{ "assetId": "one", "durationMs": null }] });
        assert_eq!(place(&unknown, 0.5), None);
        assert_eq!(place(&json!({ "assets": [] }), 0.5), None);
    }

    #[test]
    fn an_operation_id_is_a_uuid() {
        let id = operation_id().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(id.as_bytes()[14], b'4');
        assert!(b"89ab".contains(&id.as_bytes()[19]));
    }
}
