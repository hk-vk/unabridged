//! Finished status: read with `GET /1.0/stats/status/finished`, written
//! through the website's "Mark as Finished" action.
//!
//! The API has no documented write for the mark, and none of the open
//! clients have one. The audible.<tld> library page does: its button posts
//! `/library/markAsFinished/{asin}` (or `markAsUnfinished`) with a CSRF
//! token from the page. The page needs website cookies, which Amazon issues
//! for the device's refresh token (`/ap/exchangetoken/cookies`, the exchange
//! the `audible` Python package uses).

use reqwest::header::{COOKIE, HeaderValue};

use crate::credentials::Secret;
use crate::error::{Error, Result};
use crate::http::HttpClient;
use crate::models::{Asin, FinishedStatus, FinishedStatusPage};

/// Every title's finished record. Titles never marked have none.
pub async fn statuses(http: &HttpClient) -> Result<Vec<FinishedStatus>> {
    let mut out = Vec::new();
    let mut token: Option<String> = None;
    // A guard against a server that hands back the same token forever.
    for _ in 0..50 {
        let mut query = vec![("start_date", "2000-01-01T00:00:00Z".to_owned())];
        if let Some(token) = &token {
            query.push(("continuation_token", token.clone()));
        }
        let page: FinishedStatusPage = http.get_json("/1.0/stats/status/finished", &query).await?;
        out.extend(page.mark_as_finished_status_list);
        match page.continuation_token.filter(|next| !next.is_empty()) {
            Some(next) if token.as_ref() != Some(&next) => token = Some(next),
            _ => break,
        }
    }
    Ok(out)
}

/// Mark `asin` finished or unfinished on Audible, as the website's button
/// does. `domain` is the marketplace's top-level domain (`com`, `in`).
pub async fn set(
    http: &HttpClient,
    domain: &str,
    refresh_token: &Secret,
    asin: &Asin,
    finished: bool,
) -> Result<()> {
    let cookies = website_cookies(http, domain, refresh_token).await?;
    let token = csrf_token(http, &cookies, asin).await?;
    let action = if finished {
        "markAsFinished"
    } else {
        "markAsUnfinished"
    };
    let url = format!("{}/library/{action}/{asin}", http.endpoints().audible_www);
    let response = http
        .reqwest()
        .post(url)
        .header(COOKIE, cookies)
        .header("X-Requested-With", "XMLHttpRequest")
        .form(&[("MarkAsFinishedCsrfToken", token.as_str())])
        .send()
        .await
        .map_err(Error::Network)?;
    let status = response.status().as_u16();
    let body = response.text().await.map_err(Error::Network)?;
    // The reply is JSON with its own status: {"message": "...", "status": 200}.
    let ok = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|value| value.get("status")?.as_u64())
        .is_some_and(|code| code == 200);
    if status == 200 && ok {
        Ok(())
    } else {
        Err(Error::Api {
            status,
            message: format!(
                "{action} was refused: {}",
                body.chars().take(200).collect::<String>()
            ),
        })
    }
}

/// Website cookies for `.audible.<domain>`, as one `Cookie` header value.
async fn website_cookies(
    http: &HttpClient,
    domain: &str,
    refresh_token: &Secret,
) -> Result<HeaderValue> {
    let url = format!("{}/ap/exchangetoken/cookies", http.endpoints().amazon_www);
    let cookie_domain = format!(".audible.{domain}");
    let response = http
        .reqwest()
        .post(url)
        .form(&[
            ("app_name", "Audible"),
            (
                "app_version",
                crate::auth::DeviceProfile::IPHONE.app_version,
            ),
            ("source_token", refresh_token.expose()),
            ("requested_token_type", "auth_cookies"),
            ("source_token_type", "refresh_token"),
            ("domain", cookie_domain.as_str()),
        ])
        .send()
        .await
        .map_err(Error::Network)?;
    let status = response.status().as_u16();
    let body = response.bytes().await.map_err(Error::Network)?;
    if status != 200 {
        return Err(Error::Auth(format!(
            "website sign-in failed (HTTP {status})"
        )));
    }
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| Error::decode("/ap/exchangetoken/cookies", e))?;
    let header = cookie_header(&value)
        .ok_or_else(|| Error::Auth("website sign-in returned no cookies".into()))?;
    HeaderValue::from_str(&header).map_err(|_| Error::Auth("website cookies were not valid".into()))
}

/// `name=value; ...` from the exchange's `response.tokens.cookies`, a map of
/// domain to cookie list.
fn cookie_header(value: &serde_json::Value) -> Option<String> {
    let domains = value.pointer("/response/tokens/cookies")?.as_object()?;
    let pairs: Vec<String> = domains
        .values()
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter_map(|cookie| {
            let name = cookie.get("Name")?.as_str()?;
            let value = cookie.get("Value")?.as_str()?.replace('"', "");
            Some(format!("{name}={value}"))
        })
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

/// The library page's "Mark as Finished" CSRF token for `asin`. The page is
/// first asked for just that title; the whole library is the fallback.
async fn csrf_token(http: &HttpClient, cookies: &HeaderValue, asin: &Asin) -> Result<String> {
    let base = &http.endpoints().audible_www;
    for url in [
        format!("{base}/library/titles?searchKeywords={asin}"),
        format!("{base}/library/titles"),
    ] {
        let html = http
            .reqwest()
            .get(url)
            .header(COOKIE, cookies.clone())
            .send()
            .await
            .map_err(Error::Network)?
            .text()
            .await
            .map_err(Error::Network)?;
        if let Some(token) = token_in_page(&html, asin) {
            return Ok(token);
        }
    }
    Err(Error::NotFound {
        message: format!("no Mark as Finished button for {asin} on the library page"),
    })
}

/// The `markAsFinishedToken` input that follows the title's button.
fn token_in_page(html: &str, asin: &Asin) -> Option<String> {
    let start = html.find(&format!("mark-as-finished-button-{asin}"))?;
    let rest = html[start..].split("name=\"markAsFinishedToken\"").nth(1)?;
    let value = rest.split("value=\"").nth(1)?.split('"').next()?;
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_titles_own_token() {
        let html = r#"
            <span id="mark-as-finished-button-B000000001"></span>
            <input type="hidden" name="markAsFinishedToken" value="first" class="markAsFinished-csrf-token">
            <span id="mark-as-finished-button-B000000002"></span>
            <input type="hidden" name="markAsFinishedToken" value="second" class="markAsFinished-csrf-token">
        "#;
        let asin = Asin::new("B000000002").unwrap();
        assert_eq!(token_in_page(html, &asin).as_deref(), Some("second"));
        let missing = Asin::new("B000000009").unwrap();
        assert_eq!(token_in_page(html, &missing), None);
    }

    #[test]
    fn joins_cookies_from_every_domain() {
        let value = serde_json::json!({"response": {"tokens": {"cookies": {
            ".audible.in": [{"Name": "session-id", "Value": "\"1\""}],
            ".amazon.in": [{"Name": "at-acbin", "Value": "2"}]
        }}}});
        let header = cookie_header(&value).unwrap();
        assert!(header.contains("session-id=1"));
        assert!(header.contains("at-acbin=2"));
    }
}
