//! Server-side reads of a public origin.
//!
//! The browser never talks to a third-party instance: a shared link is resolved by this
//! host and the bytes are handed back same-origin. A signed-in reader's own home instance
//! is asked first to resolve the link, so the home server pulls the remote copy it keeps.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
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

/// A JSON answer from a Nodus origin, with the two page headers it may carry.
struct OriginReply {
    body: Value,
    link: Option<String>,
    backfill: Option<String>,
}

/// One header as a string, when the origin sent a readable value.
fn header_text(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// Attaches the forwarded `Link` and `X-Nodus-Backfill` headers to a relayed response.
fn with_meta(mut response: Response, link: Option<&str>, backfill: Option<&str>) -> Response {
    if let Some(link) = link.and_then(|value| HeaderValue::from_str(value).ok()) {
        response.headers_mut().insert(header::LINK, link);
    }
    let backfill = backfill.map(str::trim).filter(|value| {
        value.eq_ignore_ascii_case("pending") || value.eq_ignore_ascii_case("complete")
    });
    if let Some(backfill) = backfill.and_then(|value| HeaderValue::from_str(value).ok()) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("x-nodus-backfill"), backfill);
    }
    response
}

/// One read of this origin's own copy, with its paging headers kept.
async fn local_reply(headers: &HeaderMap, path: &str, remote_host: &str) -> Option<OriginReply> {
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
    let link = header_text(response.headers(), header::LINK.as_str());
    let backfill = header_text(response.headers(), "x-nodus-backfill");
    let body = read_json(response, MAX_RELAY_BYTES).await?;
    Some(OriginReply {
        body,
        link,
        backfill,
    })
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
    local_reply(headers, path, remote_host)
        .await
        .map(|reply| reply.body)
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
/// did send is forwarded and only the absent ones fall back. An explicit `null` is treated
/// as absent: the SDK's typed fields default on a missing member, not on a `null` value.
fn forwarded(source: &Value, key: &str, default: Value) -> Value {
    source
        .get(key)
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or(default)
}

/// A string member, or the empty string when the origin omitted it or sent `null`.
fn string_member(source: &Value, key: &str) -> Value {
    source
        .get(key)
        .filter(|value| value.is_string())
        .cloned()
        .unwrap_or_else(|| Value::String(String::new()))
}

/// An array member as a vector of entries; absent or `null` is empty.
fn array_entries(source: &Value, key: &str) -> Vec<Value> {
    source
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// One picture rendition in the SDK's `PictureShape` shape.
///
/// The hydrator reports only width and height for a rendition, while the SDK's model also
/// requires the `"WxH"` size and the aspect ratio. Completing those here keeps the forwarded
/// picture metadata decodable instead of turning the whole account into a parse failure.
fn picture_shape(value: Option<&Value>) -> Value {
    let Some(shape) = value.and_then(Value::as_object) else {
        return Value::Null;
    };
    let width = shape
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|width| u32::try_from(width).ok());
    let height = shape
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|height| u32::try_from(height).ok());
    let (Some(width), Some(height)) = (width, height) else {
        return Value::Null;
    };
    let size = shape
        .get("size")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{width}x{height}"));
    let aspect = shape
        .get("aspect")
        .and_then(Value::as_f64)
        .unwrap_or_else(|| {
            if height == 0 {
                0.0
            } else {
                f64::from(width) / f64::from(height)
            }
        });
    serde_json::json!({
        "width": width,
        "height": height,
        "size": size,
        "aspect": aspect
    })
}

/// Picture metadata normalized to the SDK's `PictureMeta` shape.
fn picture_meta(value: Option<&Value>) -> Value {
    let Some(meta) = value.and_then(Value::as_object) else {
        return Value::Null;
    };
    serde_json::json!({
        "original": picture_shape(meta.get("original")),
        "small": picture_shape(meta.get("small"))
    })
}

/// The mentions in a status, normalized to the SDK's minimal mention fields.
fn hydrated_mentions(post: &Value) -> Value {
    let items = array_entries(post, "mentions")
        .into_iter()
        .filter_map(|mention| {
            mention.as_object().cloned().map(|mention| {
                let mention = Value::Object(mention);
                let acct = mention
                    .get("acct")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let username = mention
                    .get("username")
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| acct.split('@').next().unwrap_or(acct));
                serde_json::json!({
                    "id": string_member(&mention, "id"),
                    "username": username,
                    "acct": acct,
                    "url": string_member(&mention, "url")
                })
            })
        })
        .collect();
    Value::Array(items)
}

/// The tags in a status, with the fields the SDK model requires present.
fn hydrated_tags(post: &Value) -> Value {
    let items = array_entries(post, "tags")
        .into_iter()
        .filter_map(|tag| {
            tag.as_object().cloned().map(|tag| {
                let tag = Value::Object(tag);
                serde_json::json!({
                    "id": forwarded(&tag, "id", Value::Null),
                    "name": string_member(&tag, "name"),
                    "url": string_member(&tag, "url"),
                    "history": Value::Array(array_entries(&tag, "history")),
                    "following": forwarded(&tag, "following", Value::Bool(false)),
                    "statuses_count": forwarded(&tag, "statuses_count", Value::Null),
                    "following_count": forwarded(&tag, "following_count", Value::Null)
                })
            })
        })
        .collect();
    Value::Array(items)
}

/// The poll in a status, with option titles the SDK's `PollOption` requires.
fn hydrated_poll(post: &Value) -> Value {
    let Some(poll) = post.get("poll").filter(|poll| poll.is_object()) else {
        return Value::Null;
    };
    let options: Vec<Value> = array_entries(poll, "options")
        .into_iter()
        .filter_map(|option| {
            option.as_object().cloned().map(|option| {
                let option = Value::Object(option);
                serde_json::json!({
                    "title": string_member(&option, "title"),
                    "votes_count": forwarded(&option, "votes_count", Value::Null)
                })
            })
        })
        .collect();
    serde_json::json!({
        "id": string_member(poll, "id"),
        "expires_at": forwarded(poll, "expires_at", Value::Null),
        "expired": forwarded(poll, "expired", Value::Bool(false)),
        "multiple": forwarded(poll, "multiple", Value::Bool(false)),
        "votes_count": forwarded(poll, "votes_count", Value::from(0)),
        "voters_count": forwarded(poll, "voters_count", Value::Null),
        "voted": forwarded(poll, "voted", Value::Bool(false)),
        "own_votes": Value::Array(array_entries(poll, "own_votes")),
        "options": options,
        "emojis": Value::Array(array_entries(poll, "emojis"))
    })
}

/// One nested status (boost or quote) converted to a complete SDK `Status`.
///
/// Forwarding the nested document raw left a partial object that failed the browser's
/// `Status` decode and dropped the hydrated page; converting it through the same builder,
/// with its own author when the origin sent one and the outer account otherwise, keeps the
/// nested post complete.
fn hydrated_nested_status(value: Option<&Value>, account: &Value) -> Value {
    let Some(value) = value.filter(|value| value.is_object()) else {
        return Value::Null;
    };
    let nested_account = value
        .get("account")
        .filter(|account| account.is_object())
        .unwrap_or(account);
    hydrated_status(value, nested_account)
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
        .filter(|value| value.is_array())
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let avatar_decorations = account
        .get("avatar_decorations")
        .or_else(|| account.get("avatarDecorations"))
        .filter(|value| value.is_array())
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let fields: Vec<Value> = array_entries(account, "fields")
        .into_iter()
        .filter_map(|field| {
            field.as_object().cloned().map(|field| {
                let field = Value::Object(field);
                serde_json::json!({
                    "name": string_member(&field, "name"),
                    "value": string_member(&field, "value")
                })
            })
        })
        .collect();
    serde_json::json!({
        "id": string_member(account, "id"),
        "username": username,
        "acct": acct,
        "display_name": string_member(account, "display_name"),
        "note": string_member(account, "note"),
        "url": string_member(account, "url"),
        "avatar": string_member(account, "avatar"),
        "avatar_meta": picture_meta(account.get("avatar_meta")),
        "header": string_member(account, "header"),
        "header_meta": picture_meta(account.get("header_meta")),
        "language": forwarded(account, "language", Value::Null),
        "location": forwarded(account, "location", Value::Null),
        "birthday": forwarded(account, "birthday", Value::Null),
        "avatar_blurhash": forwarded(account, "avatar_blurhash", Value::Null),
        "banner_blurhash": forwarded(account, "banner_blurhash", Value::Null),
        "followers_count": forwarded(account, "followers_count", Value::from(0)),
        "following_count": forwarded(account, "following_count", Value::from(0)),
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
        "emojis": Value::Array(array_entries(account, "emojis")),
        "roles": Value::Array(array_entries(account, "roles")),
        "avatar_decorations": avatar_decorations,
        "is_cat": account
            .get("is_cat")
            .or_else(|| account.get("isCat"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        "online_status": account
            .get("online_status")
            .or_else(|| account.get("onlineStatus"))
            .cloned()
            .unwrap_or(Value::Null),
        "followers_visibility": account
            .get("followers_visibility")
            .or_else(|| account.get("followersVisibility"))
            .cloned()
            .unwrap_or(Value::Null),
        "following_visibility": account
            .get("following_visibility")
            .or_else(|| account.get("followingVisibility"))
            .cloned()
            .unwrap_or(Value::Null),
        "fields": Value::Array(fields)
    })
}

fn hydrated_status(post: &Value, account: &Value) -> Value {
    let media: Vec<Value> = post
        .get("media")
        .or_else(|| post.get("media_attachments"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|media| {
                    let width = media
                        .get("width")
                        .or_else(|| media.pointer("/meta/original/width"))
                        .or_else(|| media.get("meta_width"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let height = media
                        .get("height")
                        .or_else(|| media.pointer("/meta/original/height"))
                        .or_else(|| media.get("meta_height"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    serde_json::json!({
                        "id": media
                            .get("id")
                            .and_then(Value::as_str)
                            .or_else(|| media.get("url").and_then(Value::as_str))
                            .unwrap_or_default(),
                        "type": media
                            .get("kind")
                            .or_else(|| media.get("type"))
                            .and_then(Value::as_str)
                            .unwrap_or("unknown"),
                        "url": forwarded(media, "url", Value::Null),
                        "preview_url": forwarded(media, "preview_url", Value::Null),
                        "description": forwarded(media, "description", Value::Null),
                        "blurhash": forwarded(media, "blurhash", Value::Null),
                        "meta_width": width,
                        "meta_height": height,
                        "sensitive": forwarded(media, "sensitive", Value::Bool(false)),
                        "processing_state": forwarded(media, "processing_state", Value::Null),
                        "processing_progress": forwarded(media, "processing_progress", Value::Null),
                        "meta": {
                            "original": {
                                "width": width,
                                "height": height
                            }
                        }
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let created_at = post
        .get("published")
        .or_else(|| post.get("created_at"))
        .filter(|value| value.is_string())
        .cloned()
        .unwrap_or_else(|| Value::String(String::new()));
    serde_json::json!({
        "id": string_member(post, "id"),
        "created_at": created_at,
        "content": string_member(post, "content"),
        "url": forwarded(post, "url", Value::Null),
        "visibility": forwarded(post, "visibility", Value::String("public".to_owned())),
        "sensitive": forwarded(post, "sensitive", Value::Bool(false)),
        "spoiler_text": string_member(post, "spoiler_text"),
        "favourites_count": forwarded(post, "favourites_count", Value::from(0)),
        "reblogs_count": forwarded(post, "reblogs_count", Value::from(0)),
        "replies_count": forwarded(post, "replies_count", Value::from(0)),
        "favourited": forwarded(post, "favourited", Value::Bool(false)),
        "reblogged": forwarded(post, "reblogged", Value::Bool(false)),
        "bookmarked": forwarded(post, "bookmarked", Value::Bool(false)),
        "reblog": hydrated_nested_status(post.get("reblog"), account),
        "quote": hydrated_nested_status(post.get("quote"), account),
        "in_reply_to_id": forwarded(post, "in_reply_to_id", Value::Null),
        "language": forwarded(post, "language", Value::Null),
        "content_format": forwarded(post, "content_format", Value::Null),
        "content_source": forwarded(post, "content_source", Value::Null),
        "media_attachments": media,
        "emojis": Value::Array(array_entries(post, "emojis")),
        "mentions": hydrated_mentions(post),
        "tags": hydrated_tags(post),
        "card": forwarded(post, "card", Value::Null),
        "reactions": Value::Array(array_entries(post, "reactions")),
        "poll": hydrated_poll(post),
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
    remote_reply(url, token).await.map(|reply| reply.body)
}

/// One upstream read with the paging headers kept beside the body.
async fn remote_reply(url: &str, token: Option<&str>) -> Option<OriginReply> {
    let client = external_client().ok()?;
    let mut request = client.get(url);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let link = header_text(response.headers(), header::LINK.as_str());
    let backfill = header_text(response.headers(), "x-nodus-backfill");
    let body = read_json(response, MAX_RELAY_BYTES).await?;
    Some(OriginReply {
        body,
        link,
        backfill,
    })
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
    let link = header_text(response.headers(), header::LINK.as_str());
    let backfill = header_text(response.headers(), "x-nodus-backfill");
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
    with_meta(
        (status, [(header::CONTENT_TYPE, "application/json")], body).into_response(),
        link.as_deref(),
        backfill.as_deref(),
    )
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
    Query(before): Query<Before>,
) -> Response {
    if !valid_target(&host, &id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if before.max_id.as_deref().is_some_and(|max| !id_valid(max)) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let suffix = before.query(None);
    if let Some(focal) = local_json(&headers, &format!("/api/v1/statuses/{id}"), &host).await
        && let Some(reply) = local_reply(
            &headers,
            &format!("/api/v1/statuses/{id}/context{suffix}"),
            &host,
        )
        .await
    {
        let OriginReply {
            body,
            link,
            backfill,
        } = reply;
        if let Some(body) = context_from_origin(&focal, Some(body), &host) {
            return with_meta(
                Json(body).into_response(),
                link.as_deref(),
                backfill.as_deref(),
            );
        }
    }
    let (target, id, token) = status_target(&app, &headers, &host, &id).await;
    relay(
        format!("https://{target}/api/v1/statuses/{id}/context{suffix}"),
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

#[derive(Debug, Default, Deserialize)]
pub struct Before {
    pub(crate) max_id: Option<String>,
    /// Page size the caller asked for; the origin clamps it.
    pub(crate) limit: Option<u32>,
    #[serde(default)]
    pub(crate) offset: Option<u32>,
    #[serde(default)]
    pub(crate) only_media: Option<bool>,
    #[serde(default)]
    pub(crate) exclude_replies: Option<bool>,
    #[serde(default)]
    pub(crate) exclude_reblogs: Option<bool>,
    #[serde(default)]
    pub(crate) only_replies: Option<bool>,
    #[serde(default)]
    pub(crate) pinned: Option<bool>,
    #[serde(default)]
    pub(crate) sort: Option<String>,
}

impl Before {
    /// The first page: no `max_id` bound.
    #[must_use]
    pub(crate) fn first() -> Self {
        Self::default()
    }

    /// The query string for one paged origin read.
    ///
    /// `default_limit` is used when the caller named none: account statuses have always
    /// asked for twenty posts, while the context endpoint keeps its own default.
    fn query(&self, default_limit: Option<u32>) -> String {
        let mut parts = Vec::new();
        if let Some(limit) = self.limit.or(default_limit) {
            parts.push(format!("limit={limit}"));
        }
        if let Some(offset) = self.offset {
            parts.push(format!("offset={offset}"));
        } else if let Some(max_id) = &self.max_id {
            parts.push(format!("max_id={max_id}"));
        }
        if self.only_media == Some(true) {
            parts.push("only_media=true".to_owned());
        }
        if self.exclude_replies == Some(true) {
            parts.push("exclude_replies=true".to_owned());
        }
        if self.exclude_reblogs == Some(true) {
            parts.push("exclude_reblogs=true".to_owned());
        }
        if self.only_replies == Some(true) {
            parts.push("only_replies=true".to_owned());
        }
        if self.pinned == Some(true) {
            parts.push("pinned=true".to_owned());
        }
        if let Some(sort) = self.sort.as_deref()
            && matches!(sort, "newest" | "oldest" | "liked" | "boosted")
            && sort != "newest"
        {
            parts.push(format!("sort={sort}"));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("?{}", parts.join("&"))
        }
    }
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
    let suffix = before.query(Some(10));
    if token.is_none()
        && let Some(account) = local_json(&headers, &format!("/api/v1/accounts/{id}"), &host).await
        && let Some(reply) = local_reply(
            &headers,
            &format!("/api/v1/accounts/{id}/statuses{suffix}"),
            &host,
        )
        .await
    {
        let OriginReply {
            body,
            link,
            backfill,
        } = reply;
        if let Some(body) = statuses_from_origin(&account, Some(body), &host) {
            return with_meta(
                Json(body).into_response(),
                link.as_deref(),
                backfill.as_deref(),
            );
        }
    }
    if let Some(reply) = remote_reply(
        &format!("https://{target}/api/v1/accounts/{id}/statuses{suffix}"),
        token.as_deref(),
    )
    .await
        && reply
            .body
            .as_array()
            .is_some_and(|items| anonymous || !items.is_empty())
    {
        let OriginReply {
            body,
            link,
            backfill,
        } = reply;
        return with_meta(
            Json(body).into_response(),
            link.as_deref(),
            backfill.as_deref(),
        );
    }
    let account = hydrate(&format!("/v1/account/{target}/{id}")).await;
    let hydrate_suffix = before
        .max_id
        .as_ref()
        .map(|max| format!("?max_id={max}"))
        .unwrap_or_default();
    let posts = hydrate(&format!(
        "/v1/account/{target}/{id}/statuses{hydrate_suffix}"
    ))
    .await;
    if let (Some(account), Some(posts)) = (account, posts) {
        let wanted_pinned = before.pinned == Some(true);
        let items: Vec<Value> = posts
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|post| hydrated_status(post, &account))
                    .filter(|status| {
                        !wanted_pinned
                            || status.get("pinned").and_then(Value::as_bool) == Some(true)
                    })
                    .collect()
            })
            .unwrap_or_default();
        return Json(Value::Array(items)).into_response();
    }
    (StatusCode::BAD_GATEWAY, "account statuses unavailable").into_response()
}

/// Query parameters for public followers/following reads.
#[derive(Debug, Default, Deserialize)]
pub struct GraphQuery {
    #[serde(default)]
    max_id: Option<String>,
    #[serde(default)]
    offset: Option<u32>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    filter: Option<String>,
    #[serde(default)]
    sort: Option<String>,
}

impl GraphQuery {
    fn query(&self) -> String {
        let limit = self.limit.unwrap_or(10).clamp(1, 80);
        let mut parts = vec![format!("limit={limit}")];
        if let Some(offset) = self.offset {
            parts.push(format!("offset={offset}"));
        } else if let Some(max) = self
            .max_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("max_id={}", urlencoding(max)));
        }
        if let Some(q) = self.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(format!("q={}", urlencoding(q)));
        }
        if let Some(filter) = self.filter.as_deref()
            && matches!(
                filter,
                "mutuals" | "follows_you" | "you_follow" | "local" | "remote"
            )
        {
            parts.push(format!("filter={filter}"));
        }
        if let Some(sort) = self.sort.as_deref()
            && matches!(sort, "followers_desc" | "followers_asc" | "name" | "recent")
        {
            parts.push(format!("sort={sort}"));
        }
        format!("?{}", parts.join("&"))
    }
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
    query: &GraphQuery,
) -> Response {
    if !valid_target(host, segment) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if query.max_id.as_deref().is_some_and(|max| !id_valid(max)) {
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
    let suffix = query.query();
    if anonymous
        && token.is_none()
        && let Some(account) = local_json(headers, &format!("/api/v1/accounts/{id}"), host).await
        && let Some(reply) = local_reply(
            headers,
            &format!("/api/v1/accounts/{id}/{edge}{suffix}"),
            host,
        )
        .await
        && let Some(body) = edges_from_origin(&account, Some(reply.body), host)
    {
        return with_meta(
            Json(body).into_response(),
            reply.link.as_deref(),
            reply.backfill.as_deref(),
        );
    }
    relay(
        format!("https://{target}/api/v1/accounts/{id}/{edge}{suffix}"),
        token.as_deref(),
    )
    .await
}

pub async fn followers(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, id)): Path<(String, String)>,
    Query(query): Query<GraphQuery>,
) -> Response {
    graph_list(&app, &headers, &host, &id, "followers", &query).await
}

pub async fn following(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((host, id)): Path<(String, String)>,
    Query(query): Query<GraphQuery>,
) -> Response {
    graph_list(&app, &headers, &host, &id, "following", &query).await
}

/// The largest upstream image this host will fetch and relay.
///
/// A profile picture is tens of kilobytes at most; 8 MiB leaves room for an animated
/// avatar's frames without letting a hostile peer buffer this process out of memory.
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// The longest image URL the proxy accepts or asks the allowlist about.
const MAX_IMAGE_URL_BYTES: usize = 2048;

/// How long an allowlist decision is cached before the origin is asked again.
const IMAGE_REFERENCE_TTL: Duration = Duration::from_secs(5 * 60);

/// The most allowlist decisions kept before the cache is cleared.
const IMAGE_REFERENCE_CACHE_MAX: usize = 4096;

/// The wall-clock budget for one allowlist check against this origin's API.
const MEDIA_REFERENCE_TIMEOUT: Duration = Duration::from_secs(3);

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
    let trimmed = raw.trim();
    if trimmed.len() > MAX_IMAGE_URL_BYTES {
        return None;
    }
    let url = reqwest::Url::parse(trimmed).ok()?;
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
    // Animated PNG is served by some instances (Misskey's own emoji endpoint among them):
    // it is a PNG as far as a browser is concerned and decodes with the same decoder.
    if media_type.eq_ignore_ascii_case("image/apng") {
        return Some("image/png");
    }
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
///
/// Before any upstream fetch, the target must also be referenced by the database (a stored
/// remote emoji, profile picture, banner, attachment, media source, or preview image).
/// Anything else is refused with 404, so this endpoint is not an open image proxy for
/// arbitrary internet URLs.
pub async fn image(Query(query): Query<ImageQuery>, headers: HeaderMap) -> Response {
    proxy_image(
        &query,
        &headers,
        |headers, url| async move { referenced_image_allowed(&headers, &url).await },
        |client, target| async move { fetch_image(&client, &target).await },
    )
    .await
}

/// One allowlist decision, kept briefly so an image grid asks the database once per URL.
#[derive(Debug, Clone, Copy)]
struct ImageReferenceDecision {
    allowed: bool,
    expires_at: Instant,
}

fn image_reference_cache() -> &'static Mutex<HashMap<String, ImageReferenceDecision>> {
    static CACHE: OnceLock<Mutex<HashMap<String, ImageReferenceDecision>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn image_reference_cache_insert(
    cache: &mut HashMap<String, ImageReferenceDecision>,
    url: String,
    decision: ImageReferenceDecision,
) {
    if cache.len() >= IMAGE_REFERENCE_CACHE_MAX {
        cache.clear();
    }
    cache.insert(url, decision);
}

fn image_reference_cache_get_at(url: &str, now: Instant) -> Option<bool> {
    let mut guard = image_reference_cache().lock().ok()?;
    let decision = guard.get(url).copied()?;
    if decision.expires_at > now {
        Some(decision.allowed)
    } else {
        guard.remove(url);
        None
    }
}

fn image_reference_cache_get(url: &str) -> Option<bool> {
    image_reference_cache_get_at(url, Instant::now())
}

fn image_reference_cache_put_until(url: &str, allowed: bool, expires_at: Instant) {
    let Ok(mut guard) = image_reference_cache().lock() else {
        return;
    };
    image_reference_cache_insert(
        &mut guard,
        url.to_owned(),
        ImageReferenceDecision {
            allowed,
            expires_at,
        },
    );
}

fn image_reference_cache_put(url: &str, allowed: bool) {
    image_reference_cache_put_until(url, allowed, Instant::now() + IMAGE_REFERENCE_TTL);
}

/// The local API path that asks this origin whether `url` is a stored media reference.
fn referenced_check_path(url: &str) -> String {
    format!("/api/v1/nodus/media/referenced?url={}", urlencoding(url))
}

/// Whether `url` is in the origin's stored media references, consulting the bounded cache
/// first.
async fn referenced_image_allowed(headers: &HeaderMap, url: &str) -> bool {
    if let Some(allowed) = image_reference_cache_get(url) {
        return allowed;
    }
    let allowed = backend_referenced_image(headers, url).await;
    image_reference_cache_put(url, allowed);
    allowed
}

/// Asks this origin's API whether it stores `url`. Any failure is a refusal: the proxy
/// fails closed rather than fetching an unproven remote target.
async fn backend_referenced_image(headers: &HeaderMap, url: &str) -> bool {
    let Some(local) = local_host_name(headers) else {
        return false;
    };
    if !host_valid(&local) {
        return false;
    }
    let client = match public_http_client(MEDIA_REFERENCE_TIMEOUT) {
        Ok(client) => client,
        Err(error) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image reference checker client unavailable");
            return false;
        }
    };
    let path = referenced_check_path(url);
    match client.get(format!("https://{local}{path}")).send().await {
        Ok(response) if response.status() == StatusCode::NO_CONTENT => true,
        Ok(response) if response.status() == StatusCode::NOT_FOUND => false,
        Ok(response) => {
            tracing::warn!(
                status = %response.status(),
                "image reference checker answered unexpectedly"
            );
            false
        }
        Err(error) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image reference checker request failed");
            false
        }
    }
}

/// One upstream answer already reduced to the bytes this proxy may relay.
#[derive(Debug)]
enum FetchedImage {
    /// An upstream image body and the allowlisted media type from its headers, if any.
    Found {
        content_type: Option<&'static str>,
        body: Vec<u8>,
    },
    /// Upstream answered 404.
    NotFound,
    /// Upstream failed, answered non-success, was too large, or served an unrelayed type.
    BadGateway,
}

/// Runs the proxy pipeline with injectable allowlist and fetch seams so tests can prove a
/// denied URL never reaches the network and an allowed one keeps the fixed headers.
async fn proxy_image<Check, CheckFut, Fetch, FetchFut>(
    query: &ImageQuery,
    headers: &HeaderMap,
    check_referenced: Check,
    fetch: Fetch,
) -> Response
where
    Check: FnOnce(HeaderMap, String) -> CheckFut,
    CheckFut: Future<Output = bool>,
    Fetch: FnOnce(reqwest::Client, reqwest::Url) -> FetchFut,
    FetchFut: Future<Output = FetchedImage>,
{
    let Some(target) = valid_image_target(&query.url) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if names_this_host(&target, local_host_name(headers).as_deref()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let requested = query.url.trim().to_owned();
    if !check_referenced(headers.clone(), requested).await {
        return StatusCode::NOT_FOUND.into_response();
    }
    let client = match external_client() {
        Ok(client) => client,
        Err(error) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image proxy client unavailable");
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    match fetch(client, target).await {
        FetchedImage::NotFound => StatusCode::NOT_FOUND.into_response(),
        FetchedImage::BadGateway => StatusCode::BAD_GATEWAY.into_response(),
        FetchedImage::Found { content_type, body } => {
            let Some(content_type) = content_type.or_else(|| sniff_image_content_type(&body))
            else {
                return StatusCode::BAD_GATEWAY.into_response();
            };
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type),
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=86400, stale-while-revalidate=604800",
                    ),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    (header::CONTENT_SECURITY_POLICY, "default-src 'none'"),
                ],
                body,
            )
                .into_response()
        }
    }
}

/// Fetches the upstream image and reduces its answer to the relaying shape.
async fn fetch_image(client: &reqwest::Client, target: &reqwest::Url) -> FetchedImage {
    let response = match fetch_image_response(client, target).await {
        Ok(response) => response,
        Err(error) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image proxy fetch failed");
            return FetchedImage::BadGateway;
        }
    };
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return FetchedImage::NotFound;
    }
    if !status.is_success() {
        return FetchedImage::BadGateway;
    }
    let header_content_type = image_content_type(response.headers());
    let body = match read_bounded(response, MAX_IMAGE_BYTES).await {
        Ok(bytes) => bytes,
        Err(BodyReadError::TooLarge) => {
            return FetchedImage::BadGateway;
        }
        Err(BodyReadError::Upstream(error)) => {
            let message = error_detail(&error);
            tracing::warn!(%message, "image proxy body read failed");
            return FetchedImage::BadGateway;
        }
    };
    FetchedImage::Found {
        content_type: header_content_type,
        body,
    }
}

/// How long to wait before retrying a throttled or failed image fetch.
fn image_retry_delay(headers: &HeaderMap, attempt: u8) -> std::time::Duration {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .map_or_else(
            || std::time::Duration::from_millis(250 * u64::from(attempt + 1)),
            |seconds| std::time::Duration::from_secs(seconds.min(2)),
        )
}

/// Fetches an upstream image, retrying transient rate limits, server errors and connection
/// failures a couple of times. Misskey's media CDN intermittently answers `429` for a
/// moment; turning that into a permanent `502` breaks every preview on a timeline.
async fn fetch_image_response(
    client: &reqwest::Client,
    target: &reqwest::Url,
) -> Result<reqwest::Response, reqwest::Error> {
    const ATTEMPTS: u8 = 3;
    let mut attempt = 0;
    loop {
        let result = client
            .get(target.clone())
            .header(header::ACCEPT, "image/*,*/*;q=0.8")
            .send()
            .await;
        match result {
            Ok(response) => {
                let retryable = response.status() == StatusCode::TOO_MANY_REQUESTS
                    || response.status().is_server_error();
                if !retryable || attempt + 1 >= ATTEMPTS {
                    return Ok(response);
                }
                let delay = image_retry_delay(response.headers(), attempt);
                drop(response);
                tokio::time::sleep(delay).await;
                attempt += 1;
            }
            Err(error) if (error.is_timeout() || error.is_connect()) && attempt + 1 < ATTEMPTS => {
                tokio::time::sleep(std::time::Duration::from_millis(
                    250 * u64::from(attempt + 1),
                ))
                .await;
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// Sniffs raster image magic bytes when an upstream CDN (such as Misskey's `.apng` emoji
/// host) serves images as `application/octet-stream`.
fn sniff_image_content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && matches!(&bytes[8..12], b"avif" | b"avis" | b"mif1" | b"msf1")
    {
        return Some("image/avif");
    }
    None
}

#[cfg(test)]
#[path = "public_api_tests.rs"]
mod tests;
