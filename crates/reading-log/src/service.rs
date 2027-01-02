//! What every tracker is asked for, and in which words.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::LogError;

/// How a tracker knows the listener. Only ever kept in the vault.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Session {
    pub(crate) token: String,
    /// What gets a new token, and when the present one runs out.
    pub(crate) refresh: Option<String>,
    pub(crate) expires_ms: Option<i64>,
    /// The server it is for, on trackers that have many.
    pub(crate) server: String,
    /// What the app is called on that server.
    pub(crate) client_id: String,
    pub(crate) client_secret: String,
}

/// A sign-in that waits for the listener to come back from the browser. Kept in
/// the vault, as Android may close the app meanwhile.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Pending {
    /// Where the browser comes back to.
    pub(crate) back: String,
    pub(crate) state: String,
    pub(crate) verifier: String,
    pub(crate) server: String,
    pub(crate) client_id: String,
    pub(crate) client_secret: String,
}

/// Who signed in.
pub(crate) struct User {
    pub(crate) id: i64,
    pub(crate) name: String,
}

/// A book as its tracker calls it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Found {
    pub(crate) book: String,
    pub(crate) edition: Option<String>,
    /// Its title there.
    #[serde(default)]
    pub(crate) title: Option<String>,
    /// The listener has a part of it, and it is the whole book.
    #[serde(default)]
    pub(crate) whole: bool,
}

/// What came of looking for a book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Look {
    Found(Found),
    /// The listener should say which one it is.
    Unsure,
    /// The tracker only has books of the listener's own, and not this one.
    Missing,
}

impl Look {
    pub(crate) fn sure(book: Option<Found>) -> Self {
        book.map_or(Self::Unsure, Self::Found)
    }
}

/// What a tracker should say of a book.
pub(crate) struct Want<'a> {
    pub(crate) book: &'a Found,
    /// None when they only marked it as finished, so nobody knows.
    pub(crate) started_day: Option<&'a str>,
    /// Set when the book is finished.
    pub(crate) finished_day: Option<&'a str>,
    /// How far, from 0 to 1.
    pub(crate) fraction: f64,
    /// When this was so, in milliseconds since 1970.
    pub(crate) at_ms: i64,
    /// Whether to change the status, and whether to change the progress.
    pub(crate) status: bool,
    pub(crate) progress: bool,
    /// Nothing was sent yet about this time through the book.
    pub(crate) first: bool,
}

/// What a tracker says of a book already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shelf {
    Reading,
    Finished,
    /// Anything else, or nothing.
    Other,
}

/// What to do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// The listener's own entry already says more, or they don't want it changed.
    LeaveAlone,
    /// Only the progress needs to change.
    Move,
    Start,
    Finish,
}

/// What came of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Reading,
    Finished,
    LeftAlone,
}

impl Want<'_> {
    pub(crate) fn step(&self, shelf: Shelf) -> Step {
        let finished = self.finished_day.is_some();
        if shelf == Shelf::Finished {
            // They marked it as finished there. That only means listening again
            // at the start of something new, not in the last minutes of the same time.
            if finished || !self.first || self.fraction >= 0.5 {
                return Step::LeaveAlone;
            }
        }
        match (self.status, shelf) {
            (true, _) if finished => Step::Finish,
            (_, Shelf::Reading) => Step::Move,
            (true, _) => Step::Start,
            (false, _) => Step::LeaveAlone,
        }
    }

    /// How far in hundredths. Short of the end, as reaching it can finish the book.
    pub(crate) fn percent(&self) -> u64 {
        ((self.fraction * 100.).floor() as u64).min(99)
    }

    pub(crate) fn when(&self) -> Result<String, LogError> {
        chrono::DateTime::from_timestamp_millis(self.at_ms)
            .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
            .ok_or_else(|| LogError::Other("no such time".into()))
    }
}

/// The code in the address a browser came back on. None when the listener said no.
pub(crate) fn code(address: &Url, pending: &Pending) -> Result<Option<String>, LogError> {
    let refused = |why: &str| LogError::Rejected(why.to_owned());
    // Any app can open this address, so only the answer to our own question counts.
    if pending.state.is_empty() || part(address, "state").as_deref() != Some(&pending.state) {
        return Err(refused("the answer is to another sign-in"));
    }
    match part(address, "error").as_deref() {
        Some("access_denied") => Ok(None),
        Some(error) => Err(refused(error)),
        None => part(address, "code")
            .map(Some)
            .ok_or_else(|| refused("the answer has no code")),
    }
}

pub(crate) fn part(address: &Url, name: &str) -> Option<String> {
    let found = address.query_pairs().find(|(key, _)| key == name);
    found.map(|(_, value)| value.into_owned())
}

/// The address of someone's own server as they typed it, without a slash at the end.
pub(crate) fn server(typed: &str) -> Result<String, LogError> {
    let typed = typed.trim();
    let whole = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let wrong = || LogError::Rejected("not an address".into());
    let address = Url::parse(&whole).map_err(|_| wrong())?;
    let web = matches!(address.scheme(), "http" | "https");
    if !web || !address.has_host() || !address.username().is_empty() {
        return Err(wrong());
    }
    let origin = address.origin().ascii_serialization();
    Ok(format!("{origin}{}", address.path().trim_end_matches('/')))
}

/// 256 random bits, as text that fits in an address.
pub(crate) fn random() -> Result<String, LogError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| LogError::Other(error.to_string()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// A tracker's answer about `what` isn't what its docs say.
pub(crate) fn unclear(what: &str) -> LogError {
    LogError::Other(format!("the answer about {what} is not what was expected"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_understood_however_it_is_typed() {
        for (typed, address) in [
            ("neodb.social", "https://neodb.social"),
            (" https://neodb.social/ ", "https://neodb.social"),
            ("http://192.168.1.5:3000", "http://192.168.1.5:3000"),
            ("home.example/books/", "https://home.example/books"),
            ("https://home.example/?a=b#c", "https://home.example"),
        ] {
            assert_eq!(server(typed).unwrap(), address);
        }
        for typed in ["", "ftp://home.example", "https://me:secret@home.example"] {
            assert!(server(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn a_step_never_takes_back_what_they_said_themselves() {
        let book = Found {
            book: "1".into(),
            edition: None,
            title: None,
            whole: false,
        };
        let want = |fraction, first, finished: Option<&'static str>, status| Want {
            book: &book,
            started_day: Some("2026-12-31"),
            finished_day: finished,
            fraction,
            at_ms: 0,
            status,
            progress: true,
            first,
        };
        let day = Some("2026-12-31");
        assert_eq!(want(0.1, true, None, true).step(Shelf::Other), Step::Start);
        assert_eq!(want(0.1, true, None, true).step(Shelf::Reading), Step::Move);
        // Listening again, against the last minutes of a book they marked early.
        assert_eq!(
            want(0.1, true, None, true).step(Shelf::Finished),
            Step::Start
        );
        assert_eq!(
            want(0.9, true, None, true).step(Shelf::Finished),
            Step::LeaveAlone
        );
        assert_eq!(
            want(0.1, false, None, true).step(Shelf::Finished),
            Step::LeaveAlone
        );
        assert_eq!(
            want(1., false, day, true).step(Shelf::Reading),
            Step::Finish
        );
        assert_eq!(want(1., true, day, true).step(Shelf::Other), Step::Finish);
        assert_eq!(
            want(1., false, day, true).step(Shelf::Finished),
            Step::LeaveAlone
        );
        // They only want their progress sent.
        assert_eq!(
            want(0.1, true, None, false).step(Shelf::Other),
            Step::LeaveAlone
        );
        assert_eq!(want(1., true, day, false).step(Shelf::Reading), Step::Move);
    }
}
