//! Reading a post without a session.
//!
//! A shared link has to work for someone who has never signed in — that is the point of
//! sharing it. The browser asks our own host, which performs the one public read of the
//! origin and hands back the bytes. That keeps third-party origins, CORS and per-instance
//! API quirks out of the client; the client only ever talks to Nodus.

use gloo_net::http::Request;
use nodus_client_core::model::{
    Account, Context, FollowListFilter, FollowListQuery, FollowListSort, ProfilePostQuery,
    ProfilePostSort, Status,
};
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
    get_page(host, &context_path(host, id, cursor)).await
}

fn context_path(host: &str, id: &str, cursor: Option<&str>) -> String {
    let mut path = format!("/status/{host}/{id}/context?limit=20");
    if let Some(cursor) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        path.push_str("&max_id=");
        path.push_str(&encode_component(cursor));
    }
    path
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
    let path = account_statuses_query_path(host, id, &ProfilePostQuery::default(), cursor);
    get_page(host, &path).await
}

/// The account's public posts narrowed by filter and/or sort order.
pub async fn account_statuses_page_query(
    host: &str,
    id: &str,
    query: &ProfilePostQuery,
    cursor: Option<&str>,
) -> Result<(Vec<Status>, PageMeta), PublicError> {
    let path = account_statuses_query_path(host, id, query, cursor);
    get_page(host, &path).await
}

fn account_statuses_query_path(
    host: &str,
    id: &str,
    query: &ProfilePostQuery,
    cursor: Option<&str>,
) -> String {
    let mut path = format!("/account/{host}/{id}/statuses?limit=10");
    if let Some(cursor) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        append_cursor(&mut path, cursor);
    }
    if query.filter.only_media() {
        path.push_str("&only_media=true");
    }
    if query.filter.exclude_replies() {
        path.push_str("&exclude_replies=true");
    }
    if query.filter.exclude_reblogs() {
        path.push_str("&exclude_reblogs=true");
    }
    if query.filter.only_replies() {
        path.push_str("&only_replies=true");
    }
    if query.pinned {
        path.push_str("&pinned=true");
    }
    if query.sort != ProfilePostSort::Newest {
        path.push_str("&sort=");
        path.push_str(query.sort.as_str());
    }
    path
}

fn append_cursor(path: &mut String, cursor: &str) {
    if let Some(offset) = cursor.strip_prefix("offset:") {
        path.push_str("&offset=");
        path.push_str(&encode_component(offset));
    } else {
        path.push_str("&max_id=");
        path.push_str(&encode_component(cursor));
    }
}

fn graph_path(
    host: &str,
    id: &str,
    edge: &str,
    cursor: Option<&str>,
    query: &FollowListQuery,
) -> String {
    let mut path = format!("/account/{host}/{id}/{edge}?limit=10");
    if let Some(cursor) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        append_cursor(&mut path, cursor);
    }
    let q = query.q.trim();
    if !q.is_empty() {
        path.push_str("&q=");
        path.push_str(&encode_component(q));
    }
    if query.filter != FollowListFilter::All {
        path.push_str("&filter=");
        path.push_str(query.filter.as_str());
    }
    if query.sort != FollowListSort::Default {
        path.push_str("&sort=");
        path.push_str(query.sort.as_str());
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
    let query = FollowListQuery {
        q: q.unwrap_or_default().to_owned(),
        ..FollowListQuery::default()
    };
    account_follow_page_query(host, id, true, &query, cursor).await
}

/// A page of the accounts this account follows publicly, with the cursor for the next page.
pub async fn account_following_page(
    host: &str,
    id: &str,
    cursor: Option<&str>,
    q: Option<&str>,
) -> Result<(Vec<Account>, PageMeta), PublicError> {
    let query = FollowListQuery {
        q: q.unwrap_or_default().to_owned(),
        ..FollowListQuery::default()
    };
    account_follow_page_query(host, id, false, &query, cursor).await
}

/// A page of an account's public followers or following with search, filter, and sort.
pub async fn account_follow_page_query(
    host: &str,
    id: &str,
    followers: bool,
    query: &FollowListQuery,
    cursor: Option<&str>,
) -> Result<(Vec<Account>, PageMeta), PublicError> {
    let edge = if followers { "followers" } else { "following" };
    get_page(host, &graph_path(host, id, edge, cursor, query)).await
}

#[cfg(test)]
mod tests {
    use nodus_client_core::model::{ProfilePostFilter, ProfilePostQuery, ProfilePostSort};

    use super::{account_statuses_query_path, context_path};

    #[test]
    fn account_statuses_query_path_appends_pinned_flag() {
        let pinned =
            account_statuses_query_path("example.org", "42", &ProfilePostQuery::pinned(), None);
        assert_eq!(
            pinned,
            "/account/example.org/42/statuses?limit=10&pinned=true"
        );

        let combined = account_statuses_query_path(
            "example.org",
            "42",
            &ProfilePostQuery {
                filter: ProfilePostFilter::MediaOnly,
                sort: ProfilePostSort::MostLiked,
                pinned: false,
            },
            Some("offset:10"),
        );
        assert_eq!(
            combined,
            "/account/example.org/42/statuses?limit=10&offset=10&only_media=true&sort=liked"
        );
    }

    #[test]
    fn account_statuses_query_path_builds_max_id_and_skips_empty_cursors() {
        let first =
            account_statuses_query_path("misskey.io", "01maj", &ProfilePostQuery::default(), None);
        assert_eq!(first, "/account/misskey.io/01maj/statuses?limit=10");
        assert!(!first.ends_with('&'), "{first}");

        let older = account_statuses_query_path(
            "misskey.io",
            "01maj",
            &ProfilePostQuery::default(),
            Some("01may"),
        );
        assert_eq!(
            older,
            "/account/misskey.io/01maj/statuses?limit=10&max_id=01may"
        );

        let empty = account_statuses_query_path(
            "misskey.io",
            "01maj",
            &ProfilePostQuery::default(),
            Some("  "),
        );
        assert_eq!(empty, first);
    }

    #[test]
    fn context_path_appends_max_id_only_when_a_cursor_exists() {
        assert_eq!(
            context_path("misskey.io", "01map", None),
            "/status/misskey.io/01map/context?limit=20"
        );
        assert_eq!(
            context_path("misskey.io", "01map", Some("01may")),
            "/status/misskey.io/01map/context?limit=20&max_id=01may"
        );
        assert_eq!(
            context_path("misskey.io", "01map", Some("")),
            "/status/misskey.io/01map/context?limit=20"
        );
    }
}
