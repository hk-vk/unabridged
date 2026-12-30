//! URL normalization and the plain-`http://` guard.
//!
//! Only the listener's explicitly configured server origin may use plain
//! `http://`. Any request or redirect to a different host over `http://` is
//! refused.

use std::time::Duration;

use reqwest::redirect::Policy;
use url::{Origin, Url};

use crate::error::AbsError;

/// Parses and normalizes a user-entered Audiobookshelf server address.
///
/// Accepts `http://` or `https://`. If no scheme is given, defaults to
/// `https://`. Strips trailing slashes, queries, and fragments.
pub(crate) fn normalize_server_url(raw: &str) -> Result<Url, AbsError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AbsError::InvalidUrl {
            reason: "enter a server address".into(),
        });
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let mut url = Url::parse(&with_scheme).map_err(|e| AbsError::InvalidUrl {
        reason: format!("invalid server address: {e}"),
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AbsError::InvalidUrl {
            reason: "server address must start with http:// or https://".into(),
        });
    }
    if url.host_str().is_none() {
        return Err(AbsError::InvalidUrl {
            reason: "server address needs a hostname".into(),
        });
    }
    url.set_query(None);
    url.set_fragment(None);
    let trimmed_path = url.path().trim_end_matches('/').to_string();
    url.set_path(&trimmed_path);
    Ok(url)
}

/// Joins a relative API path (e.g. `/api/libraries`) onto `base`.
pub(crate) fn join_server_url(base: &Url, path: &str) -> Result<Url, AbsError> {
    let base_str = base.as_str().trim_end_matches('/');
    let rel = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let target = Url::parse(&format!("{base_str}{rel}")).map_err(|e| AbsError::InvalidUrl {
        reason: format!("invalid path {path}: {e}"),
    })?;
    ensure_allowed_scheme(base, &target)?;
    Ok(target)
}

/// Ensures plain `http://` is only ever used for `allowed_server`'s own origin.
pub(crate) fn ensure_allowed_scheme(allowed_server: &Url, target: &Url) -> Result<(), AbsError> {
    if target.scheme() == "https" {
        return Ok(());
    }
    if target.scheme() == "http" && same_origin(allowed_server, target) {
        return Ok(());
    }
    Err(AbsError::CleartextRefused {
        host: target.host_str().unwrap_or("unknown").to_string(),
    })
}

pub(crate) fn same_origin(a: &Url, b: &Url) -> bool {
    let oa: Origin = a.origin();
    let ob: Origin = b.origin();
    oa == ob && oa.is_tuple()
}

/// Builds an HTTP client that blocks redirects downgrading or escaping to
/// another host over plain `http://`.
pub(crate) fn build_client(allowed_server: &Url) -> Result<reqwest::Client, AbsError> {
    let allowed = allowed_server.clone();
    let policy = Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        let next = attempt.url();
        if next.scheme() == "http" && !same_origin(&allowed, next) {
            return attempt.error("refused insecure redirect to another host");
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(45))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(8)
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_nodelay(true)
        .build()
        .map_err(|e| AbsError::Other {
            reason: format!("couldn't create HTTP client: {e}"),
        })
}

/// Builds a streaming/download client with a longer read timeout.
pub(crate) fn build_download_client(allowed_server: &Url) -> Result<reqwest::Client, AbsError> {
    let allowed = allowed_server.clone();
    let policy = Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        let next = attempt.url();
        if next.scheme() == "http" && !same_origin(&allowed, next) {
            return attempt.error("refused insecure redirect to another host");
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(8)
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_nodelay(true)
        .build()
        .map_err(|e| AbsError::Other {
            reason: format!("couldn't create download client: {e}"),
        })
}
