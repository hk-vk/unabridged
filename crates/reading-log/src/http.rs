//! Asking a tracker's GraphQL API, and what its answers mean.

use std::time::Duration;

use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde_json::{Value, json};

use crate::error::LogError;

/// How long to leave a tracker alone that is busy without saying for how long.
const BUSY_SECONDS: u64 = 60;
/// The longest a tracker can ask to be left alone, so a bad answer can't stop the log for good.
const MOST_BUSY_SECONDS: u64 = 24 * 60 * 60;

pub(crate) fn client() -> Result<Client, LogError> {
    Client::builder()
        .user_agent(concat!(
            "Unabridged/",
            env!("CARGO_PKG_VERSION"),
            " (https://unabridged.cc)"
        ))
        // A redirect could carry a token somewhere else.
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(40))
        .build()
        .map_err(|error| LogError::Other(error.to_string()))
}

/// An error on the way there or back. Without the address, which may hold a secret.
pub(crate) fn unreachable(error: reqwest::Error) -> LogError {
    LogError::Offline(error.without_url().to_string())
}

/// The answer to `query`, or why there is none.
pub(crate) async fn graphql(
    http: &Client,
    address: &str,
    token: Option<&str>,
    query: &str,
    variables: Value,
) -> Result<Value, LogError> {
    let mut request = http
        .post(address)
        .json(&json!({ "query": query, "variables": variables }));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.map_err(unreachable)?;
    let mut body: Value = accepted(response)
        .await?
        .json()
        .await
        .map_err(unreachable)?;
    if let Some(error) = body["errors"].get(0) {
        return Err(refusal(error));
    }
    Ok(body["data"].take())
}

/// `response`, if the tracker took the request.
pub(crate) async fn accepted(response: Response) -> Result<Response, LogError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        let wait = response.headers().get("retry-after");
        let wait = wait.and_then(|value| value.to_str().ok()?.parse().ok());
        return Err(LogError::Busy(
            wait.unwrap_or(BUSY_SECONDS).clamp(1, MOST_BUSY_SECONDS),
        ));
    }
    if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT {
        return Err(LogError::Busy(BUSY_SECONDS));
    }
    let body = response.text().await.unwrap_or_default();
    let reason = format!("{status}: {}", body.chars().take(200).collect::<String>());
    if body.contains("API_KEY_READ_ONLY") {
        return Err(LogError::ReadOnly);
    }
    // Hardcover answers 403 when a permission is missing, which a new sign-in asks for.
    if status == StatusCode::UNAUTHORIZED
        || (status == StatusCode::FORBIDDEN && body.contains("scope"))
    {
        return Err(LogError::SignedOut(reason));
    }
    Err(LogError::Rejected(reason))
}

/// What a GraphQL error means. Both trackers answer 200 with one.
fn refusal(error: &Value) -> LogError {
    let message = error["message"].as_str().unwrap_or("no reason").to_owned();
    let code = error["extensions"]["code"].as_str().unwrap_or_default();
    // Literal says it only in words.
    if message.to_ascii_lowercase().starts_with("unauthenticated") {
        return LogError::SignedOut(message);
    }
    match code.to_ascii_lowercase().as_str() {
        "unauthenticated" | "invalid-jwt" | "access-denied" => LogError::SignedOut(message),
        "unexpected" | "timeout" | "internal_server_error" => LogError::Busy(BUSY_SECONDS),
        _ => LogError::Rejected(message),
    }
}

/// What an address of a plain API answers.
pub(crate) enum Answer {
    Body(Value),
    /// It goes by another name now.
    Moved(String),
    Missing,
}

/// Sends a request to a plain API.
pub(crate) async fn call(request: RequestBuilder) -> Result<Answer, LogError> {
    let response = request.send().await.map_err(unreachable)?;
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Ok(Answer::Missing);
    }
    if status.is_redirection() {
        let moved = response.headers().get("location");
        let moved = moved.and_then(|address| Some(address.to_str().ok()?.to_owned()));
        return Ok(Answer::Moved(moved.unwrap_or_default()));
    }
    let body = accepted(response)
        .await?
        .bytes()
        .await
        .map_err(unreachable)?;
    if body.is_empty() {
        return Ok(Answer::Body(Value::Null));
    }
    // A page instead of an answer is a wrong address, or a Wi-Fi that wants a sign-in.
    serde_json::from_slice(&body)
        .map(Answer::Body)
        .map_err(|_| LogError::Offline("the answer is not from the tracker".into()))
}

/// The answer to a request that has to have one.
pub(crate) async fn body(request: RequestBuilder) -> Result<Value, LogError> {
    match call(request).await? {
        Answer::Body(body) => Ok(body),
        Answer::Moved(_) => Err(LogError::Rejected("it moved elsewhere".into())),
        Answer::Missing => Err(LogError::Rejected("there is no such thing".into())),
    }
}
