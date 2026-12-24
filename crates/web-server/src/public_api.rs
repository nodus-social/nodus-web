//! Server-side reads of a public origin.
//!
//! The browser never talks to a third-party instance: a shared link is resolved by this
//! host and the bytes are handed back same-origin. A signed-in reader's own home instance
//! is asked first to resolve the link, so the home server pulls the remote copy it keeps.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::Value;

use crate::validate::{host_valid, id_valid, normalized_host, public_http_client};
use crate::{App, session_of};

fn local_host() -> Option<String> {
    std::env::var("NODUS_INSTANCE_HOST").ok()
}

/// The host name a value such as `https://nodus.test` or `nodus.test:18443` names.
fn host_of(value: &str) -> &str {
    let authority = value.split_once("://").map_or(value, |(_, rest)| rest);
    let authority = authority.split('/').next().unwrap_or(authority);
    authority
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map_or(authority, |(host, _)| host)
}

/// The host name this shell answers on.
///
/// A deployment sets `NODUS_INSTANCE_HOST` (or at least `NODUS_BASE_URL`); the lab and the
/// dev loop set neither for the web role, so the browser's `Host` header names it instead.
/// Only the name is used: callers go back out over https, where Caddy terminates.
fn local_host_name(headers: &HeaderMap) -> Option<String> {
    if let Ok(host) = std::env::var("NODUS_INSTANCE_HOST")
        && !host.is_empty()
    {
        return Some(host);
    }
    if let Ok(base) = std::env::var("NODUS_BASE_URL")
        && !host_of(&base).is_empty()
    {
        return Some(host_of(&base).to_owned());
    }
    headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(host_of)
        .filter(|host| !host.is_empty())
        .map(std::borrow::ToOwned::to_owned)
}

/// A read of this origin's own copy of a post or profile that lives on another instance.
///
/// The shell links a remote post by the id this origin stores under the peer's host name,
/// so asking the peer for that id would 404 even when the peer is reachable. The origin
/// already has the row `public_page` serves; `None` means it does not hold this id (the
/// peer's own numbering, an unknown post), and the caller relays to the peer instead of
/// inventing a second lookup.
///
/// The origin answers by id alone: it is never told which host the address claimed, so a
/// caller that serves these bytes must check `answers_for` first.
async fn local_json(headers: &HeaderMap, path: &str, remote_host: &str) -> Option<Value> {
    let local = local_host_name(headers)?;
    if local == remote_host || !host_valid(&local) {
        return None;
    }
    let client = external_client().ok()?;
    let response = client
        .get(format!("https://{local}{path}"))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    read_json(response, MAX_RELAY_BYTES).await
}

/// Whether a row this origin stored is an object that lives on `host`, the instance the
/// address named.
///
/// The id alone cannot answer this, which is why it is checked rather than assumed: this
/// origin numbers its own posts and the ones it copied from peers in one space, so
/// `/status/mastodon.test/<a local id>` resolves locally and would answer 200 with
/// `"uri": "https://<this host>/@ada/..."`. The bytes are public either way, but the link
/// would claim the post lives on `mastodon.test`, and anything keyed on that path segment —
/// a cache entry, a trust ruling, a moderation badge — would read a local row as the
/// peer's. A mismatch therefore falls through to the relay, which 404s or 502s for that id
/// exactly as it would for any id the peer does not have.
///
/// The row's own links are the evidence: `uri` and `url` point at the instance that holds
/// the object, and a row that names no host at all is refused for the same reason.
fn answers_for(row: &Value, host: &str) -> bool {
    let named = ["uri", "url"]
        .into_iter()
        .filter_map(|key| row.get(key).and_then(Value::as_str))
        .map(host_of)
        .find(|named| !named.is_empty());
    match named {
        Some(named) => named == host,
        None => row
            .get("acct")
            .and_then(Value::as_str)
            .and_then(|acct| acct.rsplit_once('@'))
            .is_some_and(|(_, acct_host)| acct_host == host),
    }
}

/// The stored thread when its focal status names `host`.
///
/// The focal post is the row that proves the thread came from the host the address named.
/// The replies and boosts inside it are deliberately not checked one by one: a thread
/// legitimately carries foreign-origin replies and local boost wrappers, and requiring
/// every row to name one host would refuse every federated conversation.
fn context_from_origin(focal: &Value, context: Option<Value>, host: &str) -> Option<Value> {
    if !answers_for(focal, host) {
        return None;
    }
    let context = context?;
    context.get("ancestors").and_then(Value::as_array)?;
    context.get("descendants").and_then(Value::as_array)?;
    Some(context)
}

/// The stored status list when the account row it belongs to names `host`.
///
/// As with a thread, only the row that establishes the collection's identity is checked:
/// a page of an account's statuses can include boosts wrapped by this origin and posts
/// copied from other instances.
fn statuses_from_origin(account: &Value, statuses: Option<Value>, host: &str) -> Option<Value> {
    if !answers_for(account, host) {
        return None;
    }
    statuses.filter(Value::is_array)
}

/// The stored account list (followers or following) when its account row names `host`.
///
/// Like a status page, only the account row that establishes the collection's identity
/// is checked; an entry inside the list may itself be a local wrapper or a copy of a
/// third instance's account.
fn edges_from_origin(account: &Value, edges: Option<Value>, host: &str) -> Option<Value> {
    if !answers_for(account, host) {
        return None;
    }
    edges.filter(Value::is_array)
}

/// The kind of read a stored row may answer, which decides who it answers for.
///
/// The two differ because their addresses mean different things. A post permalink carries
/// the id this origin minted for its stored copy, so no relay can turn that id into an
/// answer — for a signed-out reader or a signed-in one. A profile address carries the
/// instance's own reference, which a signed-in reader's home instance can still resolve.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    /// A post, addressed by the id this origin minted for its copy of it.
    Post,
    /// A profile, addressed the way the instance that holds it numbers accounts.
    Profile,
}

/// The response a read may take from this origin's stored row, if any.
///
/// A post is answered for every reader. The id in `/status/{host}/{id}` (or the handle
/// address `rows.rs` builds from the status and its author) is the one this origin minted
/// for the row it copied, so the peer never had it: relaying it asks an instance for a
/// post that instance never held. That is wrong in production, not just where a private
/// peer is refused. A token cannot rescue the relay either, because the reader's home
/// instance resolves the peer's own numbering, not this origin's. So a signed-in reader is
/// served the stored row, and a reader who happens to have the post in their home instance
/// sees this origin's public copy of it.
///
/// A profile is answered for a signed-out reader only. A signed-in reader's home instance
/// resolves the profile by url and answers with their relationship to it, so the relay is
/// the better answer there and stays (`8fbabee`).
///
/// Either way the row must name the host the address named (`answers_for`); the reader's
/// session is not the check that keeps a local row from answering under a peer's name.
fn from_origin(
    read: Read,
    token: Option<&str>,
    row: Option<Value>,
    host: &str,
) -> Option<Response> {
    if read == Read::Profile && token.is_some() {
        return None;
    }
    let row = row.filter(|row| answers_for(row, host))?;
    Some(Json(row).into_response())
}

fn hydrate_base() -> Option<String> {
    std::env::var("NODUS_HYDRATE_URL").ok()
}

async fn hydrate(path: &str) -> Option<Value> {
    let base = hydrate_base()?;
    let mut request = reqwest::Client::new()
        .get(format!("{}{path}", base.trim_end_matches('/')))
        .timeout(std::time::Duration::from_secs(8));
    if let Ok(token) = std::env::var("NODUS_HYDRATE_TOKEN") {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    read_json(response, MAX_RELAY_BYTES).await
}

/// One member of `source`, or `default` when the document does not carry it.
///
/// The hydrator relays an account or post as the origin published it, so every member it
/// did send is forwarded and only the absent ones fall back. Dropping a member the origin
/// sent is what left a hydrated profile without its metadata rows or a hydrated status
/// without its counts.
fn forwarded(source: &Value, key: &str, default: Value) -> Value {
    source.get(key).cloned().unwrap_or(default)
}

fn hydrated_account(account: &Value) -> Value {
    let acct = account
        .get("acct")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let username = acct.split('@').next().unwrap_or(acct);
    let also_known_as = account
        .get("also_known_as")
        .or_else(|| account.get("alsoKnownAs"))
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    serde_json::json!({
        "id": account.get("id").cloned().unwrap_or(Value::Null),
        "username": username,
        "acct": acct,
        "display_name": account.get("display_name").cloned().unwrap_or(Value::Null),
        "note": account.get("note").cloned().unwrap_or(Value::Null),
        "url": account.get("url").cloned().unwrap_or(Value::Null),
        "avatar": account.get("avatar").cloned().unwrap_or(Value::Null),
        "avatar_meta": forwarded(account, "avatar_meta", Value::Null),
        "header": account.get("header").cloned().unwrap_or(Value::Null),
        "header_meta": forwarded(account, "header_meta", Value::Null),
        "followers_count": account.get("followers_count").cloned().unwrap_or(Value::Null),
        "following_count": account.get("following_count").cloned().unwrap_or(Value::Null),
        "statuses_count": forwarded(account, "statuses_count", Value::from(0)),
        "last_status_at": forwarded(account, "last_status_at", Value::Null),
        "bot": forwarded(account, "bot", Value::Bool(false)),
        "locked": forwarded(account, "locked", Value::Bool(false)),
        "created_at": forwarded(account, "created_at", Value::String(String::new())),
        "discoverable": forwarded(account, "discoverable", Value::Null),
        "indexable": forwarded(account, "indexable", Value::Null),
        "noindex": forwarded(account, "noindex", Value::Null),
        "moved_to": forwarded(account, "moved_to", Value::Null),
        "also_known_as": also_known_as,
        "emojis": account.get("emojis").cloned().unwrap_or(Value::Array(Vec::new())),
        "roles": account.get("roles").cloned().unwrap_or(Value::Array(Vec::new())),
        "fields": account.get("fields").cloned().unwrap_or(Value::Array(Vec::new()))
    })
}

fn hydrated_status(post: &Value, account: &Value) -> Value {
    let media: Vec<Value> = post
        .get("media")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|media| {
                    serde_json::json!({
                        "id": media
                            .get("id")
                            .and_then(Value::as_str)
                            .or_else(|| media.get("url").and_then(Value::as_str))
                            .unwrap_or_default(),
                        "type": media.get("kind").and_then(Value::as_str).unwrap_or("unknown"),
                        "url": media.get("url").cloned().unwrap_or(Value::Null),
                        "preview_url": media.get("preview_url").cloned().unwrap_or(Value::Null),
                        "description": media.get("description").cloned().unwrap_or(Value::Null),
                        "blurhash": forwarded(media, "blurhash", Value::Null),
                        "sensitive": forwarded(media, "sensitive", Value::Bool(false)),
                        "meta": {
                            "original": {
                                "width": media.get("width").cloned().unwrap_or(Value::Null),
                                "height": media.get("height").cloned().unwrap_or(Value::Null)
                            }
                        }
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    serde_json::json!({
        "id": post.get("id").cloned().unwrap_or(Value::Null),
        "created_at": post
            .get("published")
            .or_else(|| post.get("created_at"))
            .cloned()
            .unwrap_or(Value::Null),
        "content": post.get("content").cloned().unwrap_or(Value::Null),
        "url": post.get("url").cloned().unwrap_or(Value::Null),
        "visibility": forwarded(post, "visibility", Value::String("public".to_owned())),
        "sensitive": post.get("sensitive").cloned().unwrap_or(Value::Bool(false)),
        "spoiler_text": post.get("spoiler_text").cloned().unwrap_or(Value::Null),
        "favourites_count": forwarded(post, "favourites_count", Value::from(0)),
        "reblogs_count": forwarded(post, "reblogs_count", Value::from(0)),
        "replies_count": post.get("replies_count").cloned().unwrap_or(Value::Null),
        "favourited": forwarded(post, "favourited", Value::Bool(false)),
        "reblogged": forwarded(post, "reblogged", Value::Bool(false)),
        "bookmarked": forwarded(post, "bookmarked", Value::Bool(false)),
        "reblog": forwarded(post, "reblog", Value::Null),
        "quote": post.get("quote").cloned().unwrap_or(Value::Null),
        "in_reply_to_id": forwarded(post, "in_reply_to_id", Value::Null),
        "language": forwarded(post, "language", Value::Null),
        "content_format": forwarded(post, "content_format", Value::Null),
        "content_source": forwarded(post, "content_source", Value::Null),
        "media_attachments": media,
        "emojis": post.get("emojis").cloned().unwrap_or(Value::Array(Vec::new())),
        "mentions": forwarded(post, "mentions", Value::Array(Vec::new())),
        "tags": forwarded(post, "tags", Value::Array(Vec::new())),
        "card": post.get("card").cloned().unwrap_or(Value::Null),
        "reactions": post.get("reactions").cloned().unwrap_or(Value::Array(Vec::new())),
        "poll": forwarded(post, "poll", Value::Null),
        "pinned": forwarded(post, "pinned", Value::Null),
        "edited_at": forwarded(post, "edited_at", Value::Null),
        "account": hydrated_account(account)
    })
}

fn external_client() -> Result<reqwest::Client, reqwest::Error> {
    public_http_client(std::time::Duration::from_secs(12))
}

/// A sentence that names the real reason, not just "error sending request".
///
/// `reqwest::Error`'s own `Display` hides its source, which turns every failure — a DNS
/// refusal, a refused connection, a rejected certificate — into the same useless line in an
/// operator's log and in the reader's error page.
fn error_detail(error: &reqwest::Error) -> String {
    let mut message = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(source) = cause {
        message.push_str(": ");
        message.push_str(&source.to_string());
        cause = source.source();
    }
    message
}

fn valid_target(host: &str, id: &str) -> bool {
    host_valid(host) && id_valid(id)
}

/// Whether a path segment is an instance's own numbering rather than a name.
///
/// Mastodon prints decimal ids and nodus prints ULIDs; nothing else is a valid id, so any
/// other segment is treated as the account's name. Names are what the site links with,
/// ids are what the API answers with, and both have to keep working.
pub(crate) fn looks_like_id(segment: &str) -> bool {
    segment.chars().all(|c| c.is_ascii_digit())
        || (segment.len() == 26 && segment.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// The id of the account a path segment names.
///
/// A segment that is already an id is passed straight through; anything else is asked of
/// the instance the address named, through its own `accounts/lookup`, so a name is
/// resolved by the instance that owns it rather than guessed here.
pub(crate) async fn resolve_account_ref(
    host: &str,
    segment: &str,
    token: Option<&str>,
) -> Option<String> {
    if looks_like_id(segment) {
        return Some(segment.to_owned());
    }
    let acct = format!("{segment}@{host}");
    let url = format!(
        "https://{host}/api/v1/accounts/lookup?acct={}",
        urlencoding(&acct)
    );
    let account = json(&url, token).await?;
    account
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(std::borrow::ToOwned::to_owned)
}

/// The local path that asks this origin for the stored account a handle names.
///
/// The acct is encoded as one query value so `@` (and anything else a handle carries)
/// stays data rather than becoming query structure. A host or segment that is not safe
/// to put in a local path is refused here, before any request is built.
fn stored_lookup_path(host: &str, segment: &str) -> Option<String> {
    if !host_valid(host) || !id_valid(segment) {
        return None;
    }
    Some(format!(
        "/api/v1/accounts/lookup?acct={}",
        urlencoding(&format!("{segment}@{host}"))
    ))
}

/// The local path that asks this origin to resolve a handle through federated search.
///
/// `resolve=true` lets the origin resolve and store an account it does not know yet
/// through `ActivityPub`/`WebFinger`, which is how a host without Mastodon's
/// `accounts/lookup` (Misskey) is reached. The canonical `https://{host}/@{segment}`
/// profile address is encoded whole as the query value.
fn resolve_search_path(host: &str, segment: &str) -> Option<String> {
    if !host_valid(host) || !id_valid(segment) {
        return None;
    }
    Some(format!(
        "/api/v2/search?q={}&resolve=true&type=accounts&limit=1",
        urlencoding(&format!("https://{host}/@{segment}"))
    ))
}

/// The id an account row carries, when it is a safe path segment.
fn account_row_id(row: &Value) -> Option<&str> {
    row.get("id")
        .and_then(Value::as_str)
        .filter(|id| id_valid(id))
}

/// The id of a stored account row that proves it lives on `host`.
fn stored_account_id<'a>(row: &'a Value, host: &str) -> Option<&'a str> {
    if !answers_for(row, host) {
        return None;
    }
    account_row_id(row)
}

/// Whether an account row names `handle`, the name the address asked for.
///
/// A resolve search can answer with a nearby account on the same host when the handle
/// does not exist; accepting that row would silently turn a typo into somebody else's
/// profile. The host is checked by `answers_for` before this predicate is applied.
fn row_names_handle(row: &Value, handle: &str) -> bool {
    let wanted = handle.trim_start_matches('@');
    let username = row
        .get("username")
        .and_then(Value::as_str)
        .map(|name| name.trim_start_matches('@'));
    let acct_name = row.get("acct").and_then(Value::as_str).map(|acct| {
        let acct = acct.trim_start_matches('@');
        acct.split_once('@').map_or(acct, |(name, _)| name)
    });
    username.is_some_and(|name| name.eq_ignore_ascii_case(wanted))
        || acct_name.is_some_and(|name| name.eq_ignore_ascii_case(wanted))
}

/// The id of the first account a resolve search names for `segment` on `host`.
///
/// The first answer is the resolved account, but it must still prove both its host and
/// its handle before its id is used for a stored read or relay.
fn searched_account_id<'a>(value: &'a Value, host: &str, segment: &str) -> Option<&'a str> {
    let row = value
        .get("accounts")
        .and_then(Value::as_array)
        .and_then(|accounts| accounts.first())?;
    if !answers_for(row, host) || !row_names_handle(row, segment) {
        return None;
    }
    account_row_id(row)
}

/// The id an anonymous public read addresses on `host`.
///
/// The address may name a handle instead of numbering the account the way the stored and
/// relay endpoints require. This origin's stored copy is asked first because it is both
/// what an anonymous profile read serves and the only place a non-Mastodon host is
/// guaranteed to be known; a Mastodon-compatible host is then asked directly through
/// `accounts/lookup`; the origin's federated resolve search is the last resort for hosts
/// (Misskey and other `ActivityPub` servers) whose own API does not implement that lookup.
async fn public_account_id(headers: &HeaderMap, host: &str, segment: &str) -> Option<String> {
    if looks_like_id(segment) {
        return Some(segment.to_owned());
    }
    if !host_valid(host) || !id_valid(segment) {
        return None;
    }
    if let Some(path) = stored_lookup_path(host, segment)
        && let Some(row) = local_json(headers, &path, host).await
        && let Some(id) = stored_account_id(&row, host)
    {
        return Some(id.to_owned());
    }
    if let Some(id) = resolve_account_ref(host, segment, None)
        .await
        .filter(|id| id_valid(id))
    {
        return Some(id);
    }
    if let Some(path) = resolve_search_path(host, segment)
        && let Some(value) = local_json(headers, &path, host).await
        && let Some(id) = searched_account_id(&value, host, segment)
    {
        return Some(id.to_owned());
    }
    None
}

async fn json(url: &str, token: Option<&str>) -> Option<Value> {
    let client = external_client().ok()?;
    let mut request = client.get(url);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    read_json(response, MAX_RELAY_BYTES).await
}

/// The largest upstream answer this host will read or relay.
///
/// A public read is a JSON document holding at most one page of statuses or accounts;
/// 2 MiB is far above what one costs, and the cap stops a hostile peer from making this
/// process allocate until it dies.
const MAX_RELAY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug)]
enum BodyReadError {
    TooLarge,
    Upstream(reqwest::Error),
}

async fn read_bounded(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, BodyReadError> {
    let length_cap = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    if response
        .content_length()
        .is_some_and(|length| length > length_cap)
    {
        return Err(BodyReadError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(BodyReadError::Upstream)? {
        if chunk.len() > max_bytes.saturating_sub(body.len()) {
            return Err(BodyReadError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Reads a JSON answer through the same byte cap as the relay.
///
/// `reqwest::Response::json()` buffers the whole body before parsing, so a peer that
/// answers a lookup with an endless body would allocate this process to death.
async fn read_json(response: reqwest::Response, max_bytes: usize) -> Option<Value> {
    let body = read_bounded(response, max_bytes).await.ok()?;
    serde_json::from_slice(&body).ok()
}

async fn relay(url: String, token: Option<&str>) -> Response {
    let client = match external_client() {
        Ok(client) => client,
        Err(error) => {
            return (StatusCode::BAD_GATEWAY, error_detail(&error)).into_response();
        }
    };
    let mut request = client.get(&url);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = match request.send().await {
        Ok(response) => response,
        Err(error) => {
            return (StatusCode::BAD_GATEWAY, error_detail(&error)).into_response();
        }
    };
    let status = response.status();
    let body = match read_bounded(response, MAX_RELAY_BYTES).await {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(BodyReadError::TooLarge) => {
            return (StatusCode::BAD_GATEWAY, "upstream response too large").into_response();
        }
        Err(BodyReadError::Upstream(error)) => {
            return (StatusCode::BAD_GATEWAY, error_detail(&error)).into_response();
        }
    };
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// Resolve an origin account through the reader's home instance.
async fn account_target(
    app: &App,
    headers: &HeaderMap,
    host: &str,
    id: &str,
) -> (String, String, Option<String>) {
    let session = session_of(app, headers);
    if session.is_none()
        && local_host().as_deref() == Some(host)
        && let Some(local) = json(&format!("https://{host}/api/v1/accounts/{id}"), None).await
        && let Some(acct) = local.get("acct").and_then(Value::as_str)
        && let Some((remote_user, remote_host)) = acct.split_once('@')
        && !remote_user.is_empty()
        && !remote_host.contains('@')
        && host_valid(remote_host)
    {
        let resolved = hydrate(&format!("/v1/ap/account?acct={}", urlencoding(acct))).await;
        if let Some(remote) = resolved
            .as_ref()
            .and_then(|value| value.get("id"))
            .and_then(Value::as_str)
            .filter(|remote| id_valid(remote))
        {
            return (remote_host.to_owned(), remote.to_owned(), None);
        }
    }
    let Some(session) = session.filter(|session| host_valid(&session.host)) else {
        return (host.to_owned(), id.to_owned(), None);
    };
    if session.host == host {
        return (host.to_owned(), id.to_owned(), Some(session.token));
    }
    let origin = json(&format!("https://{host}/api/v1/accounts/{id}"), None).await;
    let Some(url) = origin
        .as_ref()
        .and_then(|value| value.get("url"))
        .and_then(Value::as_str)
    else {
        return (host.to_owned(), id.to_owned(), None);
    };
    let query = urlencoding(url);
    let search = json(
        &format!(
            "https://{}/api/v2/search?q={query}&resolve=true&type=accounts&limit=1",
            session.host
        ),
        Some(&session.token),
    )
    .await;
    let local = search
        .as_ref()
        .and_then(|value| value.get("accounts"))
        .and_then(Value::as_array)
        .and_then(|accounts| accounts.first())
        .and_then(|account| account.get("id"))
        .and_then(Value::as_str)
        .filter(|local| id_valid(local));
    match local {
        Some(local) => (session.host.clone(), local.to_owned(), Some(session.token)),
        None => (host.to_owned(), id.to_owned(), None),
    }
}

fn urlencoding(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The same resolution for a status, using its origin URL.
async fn status_target(
    app: &App,
    headers: &HeaderMap,
    host: &str,
    id: &str,
) -> (String, String, Option<String>) {
    let Some(session) = session_of(app, headers).filter(|session| host_valid(&session.host)) else {
        return (host.to_owned(), id.to_owned(), None);
    };
    if session.host == host {
        return (host.to_owned(), id.to_owned(), Some(session.token));
    }
    let origin = json(&format!("https://{host}/api/v1/statuses/{id}"), None).await;
    let Some(url) = origin
        .as_ref()
        .and_then(|value| value.get("url"))
        .and_then(Value::as_str)
    else {
        return (host.to_owned(), id.to_owned(), None);
    };
    let query = urlencoding(url);
    let search = json(
        &format!(
            "https://{}/api/v2/search?q={query}&resolve=true&type=statuses&limit=1",
            session.host
        ),
        Some(&session.token),
    )
    .await;
    let local = search
        .as_ref()
        .and_then(|value| value.get("statuses"))
        .and_then(Value::as_array)
        .and_then(|statuses| statuses.first())
        .and_then(|status| status.get("id"))
        .and_then(Value::as_str)
        .filter(|local| id_valid(local));
    match local {
        Some(local) => (session.host.clone(), local.to_owned(), Some(session.token)),
        None => (host.to_owned(), id.to_owned(), None),
    }
}

pub async fn status(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, id)): Path<(String, String)>,
) -> Response {
    if !valid_target(&host, &id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // The store is asked before either remote read: the id is this origin's, so the peer
    // cannot answer for it and the relay is only reached for an id this origin never
    // stored (a fresh link to the peer's own numbering), where it is the right answer.
    let token = session_of(&app, &headers).map(|session| session.token);
    let stored = local_json(&headers, &format!("/api/v1/statuses/{id}"), &host).await;
    if let Some(response) = from_origin(Read::Post, token.as_deref(), stored, &host) {
        return response;
    }
    let (target, id, token) = status_target(&app, &headers, &host, &id).await;
    relay(
        format!("https://{target}/api/v1/statuses/{id}"),
        token.as_deref(),
    )
    .await
}

pub async fn context(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, id)): Path<(String, String)>,
) -> Response {
    if !valid_target(&host, &id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(focal) = local_json(&headers, &format!("/api/v1/statuses/{id}"), &host).await
        && let Some(body) = context_from_origin(
            &focal,
            local_json(&headers, &format!("/api/v1/statuses/{id}/context"), &host).await,
            &host,
        )
    {
        return Json(body).into_response();
    }
    let (target, id, token) = status_target(&app, &headers, &host, &id).await;
    relay(
        format!("https://{target}/api/v1/statuses/{id}/context"),
        token.as_deref(),
    )
    .await
}

pub async fn account(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, segment)): Path<(String, String)>,
) -> Response {
    if !valid_target(&host, &segment) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // The address may carry the account's name; the read endpoint wants its id. An
    // anonymous read can use this origin's stored copy and resolve search; a signed-in
    // reader keeps the Mastodon lookup the home-instance relay was built on.
    let resolved = if session_of(&app, &headers).is_none() {
        public_account_id(&headers, &host, &segment).await
    } else {
        resolve_account_ref(&host, &segment, None).await
    };
    let Some(resolved) = resolved.filter(|id| id_valid(id)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (target, id, token) = account_target(&app, &headers, &host, &resolved).await;
    let stored = local_json(&headers, &format!("/api/v1/accounts/{id}"), &host).await;
    if let Some(response) = from_origin(Read::Profile, token.as_deref(), stored, &host) {
        return response;
    }
    relay(
        format!("https://{target}/api/v1/accounts/{id}"),
        token.as_deref(),
    )
    .await
}

#[derive(Debug, Deserialize)]
pub struct Before {
    max_id: Option<String>,
}

pub async fn account_statuses(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, segment)): Path<(String, String)>,
    Query(before): Query<Before>,
) -> Response {
    if !valid_target(&host, &segment) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if before.max_id.as_deref().is_some_and(|max| !id_valid(max)) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let anonymous = session_of(&app, &headers).is_none();
    let id = if anonymous {
        match public_account_id(&headers, &host, &segment).await {
            Some(id) => id,
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    } else {
        segment
    };
    let (target, id, token) = account_target(&app, &headers, &host, &id).await;
    let suffix = before
        .max_id
        .as_ref()
        .map(|max| format!("?max_id={max}"))
        .unwrap_or_default();
    if token.is_none()
        && let Some(account) = local_json(&headers, &format!("/api/v1/accounts/{id}"), &host).await
        && let Some(body) = statuses_from_origin(
            &account,
            local_json(
                &headers,
                &format!(
                    "/api/v1/accounts/{id}/statuses?limit=20{}",
                    suffix.replace('?', "&")
                ),
                &host,
            )
            .await,
            &host,
        )
    {
        return Json(body).into_response();
    }
    if let Some(value) = json(
        &format!(
            "https://{target}/api/v1/accounts/{id}/statuses?limit=20{}",
            suffix.replace('?', "&")
        ),
        token.as_deref(),
    )
    .await
        && value
            .as_array()
            .is_some_and(|items| anonymous || !items.is_empty())
    {
        return Json(value).into_response();
    }
    let account = hydrate(&format!("/v1/account/{target}/{id}")).await;
    let posts = hydrate(&format!("/v1/account/{target}/{id}/statuses{suffix}")).await;
    if let (Some(account), Some(posts)) = (account, posts) {
        let items: Vec<Value> = posts
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|post| hydrated_status(post, &account))
                    .collect()
            })
            .unwrap_or_default();
        return Json(Value::Array(items)).into_response();
    }
    (StatusCode::BAD_GATEWAY, "account statuses unavailable").into_response()
}

/// One of an account's public graph lists.
///
/// A signed-out reader's handle is resolved first; the stored list this origin keeps is
/// served when its account row names `host`, and otherwise the read relays exactly as it
/// did before. A signed-in read keeps its previous behaviour: the id is passed through
/// to the home-instance target.
async fn graph_list(
    app: &App,
    headers: &HeaderMap,
    host: &str,
    segment: &str,
    edge: &str,
) -> Response {
    if !valid_target(host, segment) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let anonymous = session_of(app, headers).is_none();
    let resolved = if anonymous {
        match public_account_id(headers, host, segment).await {
            Some(resolved) => resolved,
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    } else {
        segment.to_owned()
    };
    let (target, id, token) = account_target(app, headers, host, &resolved).await;
    if anonymous
        && token.is_none()
        && let Some(account) = local_json(headers, &format!("/api/v1/accounts/{id}"), host).await
        && let Some(body) = edges_from_origin(
            &account,
            local_json(
                headers,
                &format!("/api/v1/accounts/{id}/{edge}?limit=40"),
                host,
            )
            .await,
            host,
        )
    {
        return Json(body).into_response();
    }
    relay(
        format!("https://{target}/api/v1/accounts/{id}/{edge}?limit=40"),
        token.as_deref(),
    )
    .await
}

pub async fn followers(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, id)): Path<(String, String)>,
) -> Response {
    graph_list(&app, &headers, &host, &id, "followers").await
}

pub async fn following(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, id)): Path<(String, String)>,
) -> Response {
    graph_list(&app, &headers, &host, &id, "following").await
}

/// The largest upstream image this host will fetch and relay.
///
/// A profile picture is tens of kilobytes at most; 8 MiB leaves room for an animated
/// avatar's frames without letting a hostile peer buffer this process out of memory.
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// The upstream raster image types this host will relay to a browser.
///
/// `image/svg+xml` is a document that can run script, and `text/html` is a document at all:
/// handing either back on this origin's address would turn an `<img src>` into a page this
/// site vouches for, so only raster formats are listed.
const IMAGE_CONTENT_TYPES: [&str; 8] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/bmp",
    "image/x-icon",
    "image/vnd.microsoft.icon",
];

/// The target of an image proxy request, when `raw` is an absolute public `https` URL.
///
/// The check runs before a request is built; the outbound client repeats the
/// loopback/private/metadata refusal at DNS and redirect time, so a public host name that
/// resolves to `127.0.0.1` is refused by the resolver as well.
fn valid_image_target(raw: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    host_valid(&normalized_host(&url)).then_some(url)
}

/// Whether an image target names this host, which would make the proxy fetch itself.
///
/// A picture URL back on this origin is already same-origin, and fetching it from here would
/// recurse once per hop until the connection budget ran out. The host is compared without
/// its port and without case, the way `local_host_name` reads this host's own name.
fn names_this_host(target: &reqwest::Url, local_host: Option<&str>) -> bool {
    let Some(local) = local_host.map(host_of).filter(|host| !host.is_empty()) else {
        return false;
    };
    target
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case(local))
}

/// The raster image type of an upstream answer, or `None` when it may not be relayed.
///
/// Only the media type is read, ignoring parameters and case; the response this host sends
/// carries the allowlisted name, never the header value the peer wrote.
fn image_content_type(headers: &HeaderMap) -> Option<&'static str> {
    let value = headers.get(header::CONTENT_TYPE)?.to_str().ok()?;
    let media_type = value.split(';').next().unwrap_or(value).trim();
    IMAGE_CONTENT_TYPES
        .into_iter()
        .find(|known| media_type.eq_ignore_ascii_case(known))
}

/// The query of `GET /public-api/image`.
#[derive(Debug, Deserialize)]
pub struct ImageQuery {
    url: String,
}

/// `GET /public-api/image?url=…` — a same-origin copy of a remote profile picture.
///
/// A remote instance can serve its pictures with `Cross-Origin-Resource-Policy: same-origin`,
/// which stops a browser from drawing them on any other origin and leaves a notification's
/// author faceless. This host fetches the picture through the same SSRF-hardened client the
/// public reads use and hands the bytes back on an address the browser trusts: only raster
/// images are relayed, with a content type this host picked from the allowlist and fixed
/// cache/security headers, never headers the peer chose to send. A target on this host is
/// refused with 400: it is not remote, and proxying it would only call this host again.
pub async fn image(Query(query): Query<ImageQuery>, headers: HeaderMap) -> Response {
    let Some(target) = valid_image_target(&query.url) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if names_this_host(&target, local_host_name(&headers).as_deref()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let client = match external_client() {
        Ok(client) => client,
        Err(error) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image proxy client unavailable");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    let response = match client.get(target).send().await {
        Ok(response) => response,
        Err(error) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image proxy fetch failed");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !status.is_success() {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    let Some(content_type) = image_content_type(response.headers()) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let body = match read_bounded(response, MAX_IMAGE_BYTES).await {
        Ok(bytes) => bytes,
        Err(BodyReadError::TooLarge) => {
            return (StatusCode::BAD_GATEWAY, "upstream image too large").into_response();
        }
        Err(BodyReadError::Upstream(error)) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image proxy body read failed");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=3600"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'"),
        ],
        body,
    )
        .into_response()
}

#[cfg(test)]
#[path = "public_api_tests.rs"]
mod tests;
