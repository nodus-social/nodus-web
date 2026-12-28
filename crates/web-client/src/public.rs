//! Reading a post without a session.
//!
//! A shared link has to work for someone who has never signed in — that is the point of
//! sharing it. The browser asks our own host, which performs the one public read of the
//! origin and hands back the bytes. That keeps third-party origins, CORS and per-instance
//! API quirks out of the client; the client only ever talks to Nodus.

use gloo_net::http::Request;
use nodus_client_core::model::{Account, Context, Status};
use nodus_web::shared::pagination::PageMeta;

/// Why a public read did not produce a post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicError {
    /// The host is not a bare host name, so it cannot be put in a URL.
    BadHost,
    /// The instance answered, but not with this post — usually "not federated here".
    NotFound,
    /// The instance does not serve public posts to anonymous readers.
    Forbidden,
    /// Anything else, with the status code when there was one.
    Failed(String),
}

impl PublicError {
    /// A sentence a reader can act on.
    pub fn message(&self) -> String {
        match self {
            Self::BadHost => "That link does not name an instance.".to_owned(),
            Self::NotFound => {
                "This post is not available on that instance. It may be private, deleted, or not federated there."
                    .to_owned()
            }
            Self::Forbidden => "That instance does not show posts to visitors.".to_owned(),
            Self::Failed(detail) => format!("The instance could not be reached: {detail}"),
        }
    }
}

fn url(host: &str, path: &str) -> Result<String, PublicError> {
    // A host is a host, not a URL: no scheme, no path, no whitespace. Anything else would
    // let a link smuggle a different origin into a fetch.
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
        && host.contains('.');
    if !valid {
        return Err(PublicError::BadHost);
    }
    Ok(format!("/public-api{path}"))
}

async fn send(host: &str, path: &str) -> Result<gloo_net::http::Response, PublicError> {
    let url = url(host, path)?;
    let response = Request::get(&url)
        .send()
        .await
        .map_err(|error| PublicError::Failed(error.to_string()))?;
    match response.status() {
        200..=299 => Ok(response),
        401 | 403 => Err(PublicError::Forbidden),
        404 | 410 => Err(PublicError::NotFound),
        status => Err(PublicError::Failed(format!("HTTP {status}"))),
    }
}

async fn get<T: serde::de::DeserializeOwned>(host: &str, path: &str) -> Result<T, PublicError> {
    let response = send(host, path).await?;
    let body = response
        .text()
        .await
        .map_err(|error| PublicError::Failed(error.to_string()))?;
    serde_json::from_str(&body).map_err(|error| PublicError::Failed(error.to_string()))
}

/// One read that also carries the public page's cursor and backfill state.
async fn get_page<T: serde::de::DeserializeOwned>(
    host: &str,
    path: &str,
) -> Result<(T, PageMeta), PublicError> {
    let response = send(host, path).await?;
    let link = response.headers().get("link");
    let backfill = response.headers().get("x-nodus-backfill");
    let meta = PageMeta::from_headers(link.as_deref(), backfill.as_deref());
    let body = response
        .text()
        .await
        .map_err(|error| PublicError::Failed(error.to_string()))?;
    let value =
        serde_json::from_str(&body).map_err(|error| PublicError::Failed(error.to_string()))?;
    Ok((value, meta))
}

/// The post itself.
pub async fn status(host: &str, id: &str) -> Result<Status, PublicError> {
    get(host, &format!("/status/{host}/{id}")).await
}

/// The replies above and below it, with the cursor for the next older reply page.
pub async fn context_page(
    host: &str,
    id: &str,
    cursor: Option<&str>,
) -> Result<(Context, PageMeta), PublicError> {
    let mut path = format!("/status/{host}/{id}/context?limit=20");
    if let Some(cursor) = cursor {
        path.push_str(&format!("&max_id={cursor}"));
    }
    get_page(host, &path).await
}

/// The account behind a shared link.
pub async fn account(host: &str, id: &str) -> Result<Account, PublicError> {
    get(host, &format!("/account/{host}/{id}")).await
}

/// The account's public posts, newest first, with the cursor for the older page.
pub async fn account_statuses_page(
    host: &str,
    id: &str,
    cursor: Option<&str>,
) -> Result<(Vec<Status>, PageMeta), PublicError> {
    let mut path = format!("/account/{host}/{id}/statuses?limit=20");
    if let Some(cursor) = cursor {
        path.push_str(&format!("&max_id={cursor}"));
    }
    get_page(host, &path).await
}

fn graph_path(host: &str, id: &str, edge: &str, cursor: Option<&str>, q: Option<&str>) -> String {
    let mut path = format!("/account/{host}/{id}/{edge}?limit=40");
    if let Some(cursor) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        path.push_str("&max_id=");
        path.push_str(&encode_component(cursor));
    }
    if let Some(q) = q.map(str::trim).filter(|s| !s.is_empty()) {
        path.push_str("&q=");
        path.push_str(&encode_component(q));
    }
    path
}

fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            let hex = b"0123456789ABCDEF";
            out.push(hex[(byte >> 4) as usize] as char);
            out.push(hex[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

/// A page of the account's public followers, with the cursor for the next page.
pub async fn account_followers_page(
    host: &str,
    id: &str,
    cursor: Option<&str>,
    q: Option<&str>,
) -> Result<(Vec<Account>, PageMeta), PublicError> {
    get_page(host, &graph_path(host, id, "followers", cursor, q)).await
}

/// A page of the accounts this account follows publicly, with the cursor for the next page.
pub async fn account_following_page(
    host: &str,
    id: &str,
    cursor: Option<&str>,
    q: Option<&str>,
) -> Result<(Vec<Account>, PageMeta), PublicError> {
    get_page(host, &graph_path(host, id, "following", cursor, q)).await
}
