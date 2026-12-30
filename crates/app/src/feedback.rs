//! Feedback from Settings, sent to the website's `/api/feedback`, which files
//! it in a private GitHub repository. No account is needed, and nothing sent
//! is made public. The website answers with a code, which reads the developer's
//! answers and writes back; `crate::conversations` keeps those.
//!
//! The app is open source, so it holds no secret: the website keeps the
//! GitHub credentials and does its own checks. All this sends is what the
//! form shows: the message, the email if one was typed, and, when the switch
//! is on, the details listed beside it. Even the user agent is a bare
//! "Unabridged", so turning the details off really leaves them out.
use anyhow::{Result, bail};
use reqwest::StatusCode;

/// Where feedback goes. The site's Worker answers it.
const ENDPOINT: &str = "https://unabridged.cc/api/feedback";

/// The endpoint, or in a development build `UNABRIDGED_FEEDBACK_URL`, to try
/// the form against the site running locally (`wrangler dev`).
fn endpoint() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("UNABRIDGED_FEEDBACK_URL") {
        return url;
    }
    ENDPOINT.into()
}
/// The longest message the site takes, in characters.
pub(crate) const MAX_MESSAGE: usize = 5000;
/// The longest email the site takes.
const MAX_EMAIL: usize = 254;

/// The app details offered with feedback: plain facts, never a book title,
/// a name or an account.
pub(crate) fn details(speed: f32, source: Option<&str>) -> Vec<(&'static str, String)> {
    let os = match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    let mut details = vec![
        ("version", env!("CARGO_PKG_VERSION").to_string()),
        ("os", os.to_string()),
        ("arch", std::env::consts::ARCH.to_string()),
        ("speed", format!("{speed}×")),
    ];
    if let Some(source) = source {
        details.push(("source", source.to_string()));
    }
    details
}

/// Whether `text` looks like an email: the site's rule, so a typo is caught
/// here before sending. One `@`, a dot after it, and nothing that could
/// format or link.
pub(crate) fn looks_like_email(text: &str) -> bool {
    // Printable ASCII only, so nothing invisible or look-alike gets through.
    let plain = |part: &str| {
        !part.is_empty()
            && !part.chars().any(|c| {
                !c.is_ascii_graphic()
                    || matches!(
                        c,
                        '@' | '<'
                            | '>'
                            | '('
                            | ')'
                            | '['
                            | ']'
                            | '`'
                            | '*'
                            | '_'
                            | '~'
                            | '|'
                            | '\\'
                    )
            })
    };
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    let Some((name, top)) = domain.rsplit_once('.') else {
        return false;
    };
    text.chars().count() <= MAX_EMAIL && plain(local) && plain(name) && plain(top)
}

/// What's wrong with the form, if anything, in words for the form itself.
pub(crate) fn problem(message: &str, email: &str) -> Option<&'static str> {
    let message = message.trim();
    let email = email.trim();
    if message.is_empty() {
        Some("Write a message first.")
    } else if message.chars().count() > MAX_MESSAGE {
        Some("That’s longer than the 5,000 characters a message can be.")
    } else if !email.is_empty() && !looks_like_email(email) {
        Some("That email doesn’t look right. Check it, or leave it empty.")
    } else {
        None
    }
}

/// The JSON the site expects.
fn body(message: &str, email: &str, details: &[(&'static str, String)]) -> serde_json::Value {
    let email = email.trim();
    serde_json::json!({
        "message": message.trim(),
        "email": (!email.is_empty()).then_some(email),
        "details": details
            .iter()
            .map(|(key, value)| ((*key).to_string(), serde_json::Value::from(value.as_str())))
            .collect::<serde_json::Map<_, _>>(),
    })
}

/// Sends feedback; blocks, so run it off the main thread. Gives the code of
/// the conversation it starts, or nothing from a website too old to have them.
/// The error is a sentence for the form.
pub(crate) fn send(
    message: &str,
    email: &str,
    details: &[(&'static str, String)],
) -> Result<Option<String>> {
    if let Some(problem) = problem(message, email) {
        bail!(problem);
    }
    let answer = post("", &body(message, email, details), StatusCode::CREATED)?;
    // It was filed, so an answer that can't be read is no reason to send it again.
    Ok(serde_json::from_slice::<Filed>(&answer)
        .ok()
        .and_then(|filed| filed.code)
        .filter(|code| !code.trim().is_empty()))
}

#[derive(serde::Deserialize)]
struct Filed {
    code: Option<String>,
}

/// What the developer wrote.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Answer {
    pub(crate) id: u64,
    /// Milliseconds since 1970; the website sends a date in words.
    #[serde(deserialize_with = "moment")]
    pub(crate) at: i64,
    pub(crate) text: String,
}

/// Where the website says a conversation stands.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Standing {
    Sent,
    Replied,
    Done,
    /// No such conversation, or it was deleted.
    Unknown,
    /// Can't be told right now, or a word newer than this app.
    #[serde(other)]
    Unavailable,
}

/// What a check found out about one conversation.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct Found {
    pub(crate) code: String,
    pub(crate) status: Standing,
    #[serde(default)]
    pub(crate) answers: Vec<Answer>,
}

/// Looks for answers; blocks, like [`send`].
pub(crate) fn check(codes: &[String]) -> Result<Vec<Found>> {
    #[derive(serde::Deserialize)]
    struct Checked {
        threads: Vec<Found>,
    }
    let answer = post(
        "/check",
        &serde_json::json!({ "codes": codes }),
        StatusCode::OK,
    )?;
    Ok(serde_json::from_slice::<Checked>(&answer)?.threads)
}

/// Writes back in the conversation `code` opens; blocks, like [`send`]. Gives
/// when it was sent, by the website's clock.
pub(crate) fn write_back(code: &str, message: &str) -> Result<i64> {
    if let Some(problem) = problem(message, "") {
        bail!(problem);
    }
    let answer = post(
        "/reply",
        &serde_json::json!({ "code": code, "message": message.trim() }),
        StatusCode::CREATED,
    )?;
    Ok(serde_json::from_slice::<serde_json::Value>(&answer)
        .ok()
        .and_then(|answer| parse_moment(answer["at"].as_str()?))
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis()))
}

fn parse_moment(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.timestamp_millis())
}

/// A moment as the website writes it, or as this app saved it.
fn moment<'de, D: serde::Deserializer<'de>>(from: D) -> std::result::Result<i64, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Moment {
        Saved(i64),
        Sent(String),
    }
    match <Moment as serde::Deserialize>::deserialize(from)? {
        Moment::Saved(at) => Ok(at),
        Moment::Sent(text) => {
            parse_moment(&text).ok_or_else(|| serde::de::Error::custom("not a date"))
        }
    }
}

/// Posts to the feedback address and `path` under it, and gives the answer when
/// its status is `expected`.
fn post(path: &str, body: &serde_json::Value, expected: StatusCode) -> Result<Vec<u8>> {
    let body = serde_json::to_vec(body)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            // The message goes to the site's address and nowhere it points to.
            .redirect(reqwest::redirect::Policy::none())
            .https_only(cfg!(not(debug_assertions)))
            .user_agent("Unabridged")
            .build()?;
        let response = match client
            .post(endpoint() + path)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header("X-Unabridged-Client", "app")
            .body(body)
            .send()
            .await
        {
            Ok(response) => response,
            Err(_) => {
                bail!("Couldn’t reach the Unabridged website. Check your connection and try again.")
            }
        };
        let status = response.status();
        if status != expected {
            bail!(refusal(status.as_u16()));
        }
        // It was taken; losing the rest of the answer doesn't undo that.
        Ok(response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .unwrap_or_default())
    })
}

/// What to tell the listener when the site turns feedback away. The words
/// are the app's own, never the site's, so nothing it answers is shown.
fn refusal(status: u16) -> &'static str {
    match status {
        404 => "This conversation is no longer available.",
        413 => "That’s longer than the 5,000 characters a message can be.",
        400 | 415 => "The website didn’t accept this message. Check the email, or try again later.",
        429 => "A lot of feedback has come in. Please try again later.",
        503 => "Feedback is turned off or busy right now. Please try again later.",
        _ => "Feedback couldn’t be sent just now. Please try again later.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends a real message, end to end. Run it against the site running
    /// locally (`npx wrangler dev --port 8799` in unabridged-site):
    /// `UNABRIDGED_FEEDBACK_URL=http://localhost:8799/api/feedback cargo test
    /// -p better-audible sends_to_the_site -- --ignored`
    #[cfg(debug_assertions)]
    #[test]
    #[ignore = "files an issue; needs the site running"]
    fn sends_to_the_site() {
        // Never the real site by accident.
        assert!(
            std::env::var("UNABRIDGED_FEEDBACK_URL").is_ok(),
            "set UNABRIDGED_FEEDBACK_URL to the local site"
        );
        let code = send(
            "Test from cargo test: the feedback form reaches the site.",
            "listener@example.com",
            &details(1.25, Some("downloaded")),
        )
        .unwrap();
        // And the conversation it starts can be read and answered.
        let code = code.expect("the site gives a code");
        let codes = [code.clone(), "f".repeat(64)];
        let found = check(&codes).unwrap();
        assert_eq!(found[0].status, Standing::Sent);
        assert_eq!(found[1].status, Standing::Unknown);
        assert!(write_back(&code, "Test: writing back.").unwrap() > 0);
    }

    #[test]
    fn emails_follow_the_sites_rule() {
        assert!(looks_like_email("listener@example.com"));
        assert!(looks_like_email("a.b+c@mail.example.co.uk"));
        assert!(!looks_like_email("listener"));
        assert!(!looks_like_email("listener@example"));
        assert!(!looks_like_email("two@at@example.com"));
        assert!(!looks_like_email("space in@example.com"));
        assert!(!looks_like_email("[link](x)@example.com"));
        assert!(!looks_like_email("@example.com"));
        assert!(!looks_like_email("listener@.com"));
        assert!(!looks_like_email("listener@example."));
        // Nothing invisible or look-alike.
        assert!(!looks_like_email("secur\u{202e}ity@example.com"));
        assert!(!looks_like_email("me\u{200b}@example.com"));
        assert!(!looks_like_email("аpple@example.com"));
    }

    #[test]
    fn a_check_reads_what_the_website_answers() {
        let read = |status: &str| {
            serde_json::from_value::<Found>(serde_json::json!({
                "code": "a", "status": status,
                "answers": [{ "id": 7, "at": "2026-12-31T10:00:00Z", "text": "Fixed" }],
            }))
            .unwrap()
        };
        assert_eq!(read("replied").status, Standing::Replied);
        assert_eq!(read("replied").answers[0].at, 1_798_711_200_000);
        assert_eq!(read("unknown").status, Standing::Unknown);
        assert_eq!(read("something newer").status, Standing::Unavailable);
    }

    #[test]
    fn refusals_use_the_apps_own_words() {
        assert!(refusal(429).contains("try again later"));
        assert!(refusal(500).starts_with("Feedback couldn’t be sent"));
    }

    #[test]
    fn the_form_says_what_is_missing() {
        assert_eq!(problem("  ", ""), Some("Write a message first."));
        assert!(problem("The scrubber jumps", "").is_none());
        assert!(problem("The scrubber jumps", "me@example.com").is_none());
        assert!(problem("The scrubber jumps", "me@").is_some());
        assert!(problem(&"x".repeat(MAX_MESSAGE + 1), "").is_some());
    }

    #[test]
    fn only_what_the_form_shows_is_sent() {
        let details = details(1.5, Some("downloaded"));
        let json = body("  It works!  ", "", &details);
        assert_eq!(json["message"], "It works!");
        assert!(json["email"].is_null());
        assert_eq!(json["details"]["speed"], "1.5×");
        assert_eq!(json["details"]["source"], "downloaded");
        assert_eq!(
            json["details"].as_object().map(|details| details.len()),
            Some(5)
        );
        let none = body("Hi", " me@example.com ", &[]);
        assert_eq!(none["email"], "me@example.com");
        assert_eq!(
            none["details"].as_object().map(|details| details.len()),
            Some(0)
        );
    }
}
