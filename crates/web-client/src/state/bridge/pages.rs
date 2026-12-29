//! Reading non-timeline pages from SDK state: notifications, messages, saved, people.
//!
//! Same rule as [`super::timeline`]: a navigation is a read. A screen paints what the
//! SDK holds before any request is made, and [`ensure`] fills only what is missing or
//! older than [`TTL_MS`]. Offline, that means a page still renders — stamped with the
//! moment it was fetched, never with the pretence that it is current.

use nodus_client_core::model::{PageParams, ProfilePostQuery};
use nodus_client_core::{InstanceApi, LocalId};
use nodus_client_sdk::Command;
use nodus_client_sdk::page::{PageEntry, PageItems, PageKind};
use nodus_client_sdk::protocol::Protocol;

use super::{dispatch, handle, misskey, provider};

/// How long a page is trusted before a visit refreshes it.
pub const TTL_MS: i64 = 60_000;

/// What the SDK holds for this page, or `None` when nothing was loaded yet.
///
/// `None` and "an empty page" are different answers: the first means unknown, the
/// second means the server said there is nothing.
#[must_use]
pub fn read(kind: &PageKind) -> Option<PageEntry> {
    handle().and_then(|sdk| sdk.page(kind))
}

/// The items of a page, when they are of the expected shape.
#[must_use]
pub fn items<T>(
    kind: &PageKind,
    pick: impl FnOnce(PageItems) -> Option<Vec<T>>,
) -> Option<(Vec<T>, Option<String>)> {
    let entry = read(kind)?;
    let items = pick(entry.items)?;
    Some((items, entry.cursor))
}

/// Loads the newest page when the held one is missing or stale.
///
/// Returns `true` when a request was made.
pub async fn ensure(kind: PageKind) -> Result<bool, String> {
    ensure_after(kind, None).await
}

/// Loads one more page, older than what the reader already has.
///
/// Request deduplication and pagination state transitions are owned by `Sdk::ensure_page`.
pub async fn ensure_after(kind: PageKind, cursor: Option<String>) -> Result<bool, String> {
    let proto = provider::ensure().await;
    if proto == Protocol::Misskey {
        match &kind {
            PageKind::Conversations => {
                return misskey_conversations(cursor.as_deref()).await;
            }
            PageKind::AccountStatuses(id, query) => {
                return misskey_account_statuses(id, *query, cursor.as_deref()).await;
            }
            PageKind::FollowersFiltered(id, _) => {
                return misskey_follow_list(kind.clone(), id, true, cursor.as_deref()).await;
            }
            PageKind::FollowingFiltered(id, _) => {
                return misskey_follow_list(kind.clone(), id, false, cursor.as_deref()).await;
            }
            PageKind::Search(query) => {
                return misskey_search(query).await;
            }
            _ => {}
        }
    }
    let sdk = handle().ok_or_else(|| "the SDK is not installed".to_owned())?;
    let limit = super::actions::PAGE;
    sdk.ensure_page(kind, cursor.as_deref(), limit, TTL_MS)
        .await
        .map_err(|error| error.to_string())
}

/// Loads direct chats for a Misskey session, whose `/api/chat/history` the SDK's Mastodon
/// client cannot reach.
///
/// The SDK state machine's instance is the Mastodon client, so its page read would post
/// `/api/v1/conversations` to a server that serves only `/api/chat/history`. The bridge
/// owns that read; this writes its answer through the same `PageLoaded` command so the
/// screen reads the SDK store as it does for every other page. `chat/history` has no
/// cursor, so a continuation request has nothing older to ask for.
async fn misskey_conversations(cursor: Option<&str>) -> Result<bool, String> {
    if cursor.is_some() {
        return Ok(false);
    }
    let now = crate::platform::clock::now_ms();
    if let Some(held) = read(&PageKind::Conversations)
        && held.is_fresh(now, TTL_MS)
        && held.items != PageItems::Empty
    {
        return Ok(false);
    }
    let asked = super::session_identity();
    let bridge = misskey::current().ok_or_else(|| "Misskey bridge is not installed".to_owned())?;
    let limit = super::actions::PAGE;
    let page = bridge
        .conversations(PageParams::first(limit))
        .await
        .map_err(|error| error.to_string())?;
    if !super::still_signed_in_as(asked.as_ref()) {
        return Ok(false);
    }
    dispatch(Command::PageLoaded {
        kind: PageKind::Conversations,
        items: PageItems::Conversations(page.items),
        cursor: page.next_max_id,
        append: false,
        fetched_at: now,
    });
    Ok(true)
}

async fn misskey_account_statuses(
    id: &str,
    query: ProfilePostQuery,
    cursor: Option<&str>,
) -> Result<bool, String> {
    let now = crate::platform::clock::now_ms();
    let kind = PageKind::AccountStatuses(id.to_owned(), query);
    if cursor.is_none()
        && let Some(held) = read(&kind)
        && held.is_fresh(now, TTL_MS)
    {
        return Ok(false);
    }
    let asked = super::session_identity();
    let bridge = misskey::current().ok_or_else(|| "Misskey bridge is not installed".to_owned())?;
    let limit = super::actions::PAGE;
    let params = match cursor {
        Some(c) => PageParams::after(c, limit),
        None => PageParams::first(limit),
    };
    let page = bridge
        .account_statuses_query(&LocalId(id.to_owned()), &query, params)
        .await
        .map_err(|error| error.to_string())?;
    if !super::still_signed_in_as(asked.as_ref()) {
        return Ok(false);
    }
    dispatch(Command::StatusesUpserted {
        statuses: page.items.clone(),
    });
    dispatch(Command::PageLoaded {
        kind,
        items: PageItems::Statuses(page.items),
        cursor: page.next_max_id,
        append: cursor.is_some(),
        fetched_at: now,
    });
    Ok(true)
}

async fn misskey_follow_list(
    kind: PageKind,
    id: &str,
    followers: bool,
    cursor: Option<&str>,
) -> Result<bool, String> {
    let now = crate::platform::clock::now_ms();
    if cursor.is_none()
        && let Some(held) = read(&kind)
        && held.is_fresh(now, TTL_MS)
    {
        return Ok(false);
    }
    let asked = super::session_identity();
    let bridge = misskey::current().ok_or_else(|| "Misskey bridge is not installed".to_owned())?;
    let limit = super::actions::PAGE;
    let params = match cursor {
        Some(c) => PageParams::after(c, limit),
        None => PageParams::first(limit),
    };
    let page = if followers {
        bridge
            .account_followers(&LocalId(id.to_owned()), params)
            .await
    } else {
        bridge
            .account_following(&LocalId(id.to_owned()), params)
            .await
    }
    .map_err(|error| error.to_string())?;
    if !super::still_signed_in_as(asked.as_ref()) {
        return Ok(false);
    }
    dispatch(Command::PageLoaded {
        kind,
        items: PageItems::Accounts(page.items),
        cursor: page.next_max_id,
        append: cursor.is_some(),
        fetched_at: now,
    });
    Ok(true)
}

fn search_needs_resolve(query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.contains("://") {
        return true;
    }
    let rest = match trimmed.get(..5) {
        Some(prefix) if prefix.eq_ignore_ascii_case("acct:") => &trimmed[5..],
        _ => trimmed,
    };
    let rest = rest.trim_start_matches('@');
    let Some((user, host)) = rest.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !host.is_empty()
        && host.contains('.')
        && !host.contains('@')
        && !user.contains(char::is_whitespace)
        && !host.contains(char::is_whitespace)
}

async fn misskey_search(query: &str) -> Result<bool, String> {
    let now = crate::platform::clock::now_ms();
    let kind = PageKind::Search(query.to_owned());
    if read(&kind).is_some_and(|held| held.is_fresh(now, TTL_MS) && held.items != PageItems::Empty)
    {
        return Ok(false);
    }
    let asked = super::session_identity();
    let bridge = misskey::current().ok_or_else(|| "Misskey bridge is not installed".to_owned())?;
    let results = bridge
        .search(query, search_needs_resolve(query))
        .await
        .map_err(|error| error.to_string())?;
    if !super::still_signed_in_as(asked.as_ref()) {
        return Ok(false);
    }
    dispatch(Command::PageLoaded {
        kind: PageKind::Search(query.to_owned()),
        items: PageItems::Search(Box::new(results)),
        cursor: None,
        append: false,
        fetched_at: now,
    });
    Ok(true)
}

/// Reloads a page even when the held one is fresh.
///
/// For the editor screens: after a filter is created or a tag is featured, the local
/// copy is known to be wrong, and "known to be wrong" is the one case where the store's
/// timestamp must be ignored.
pub async fn refresh(kind: PageKind) -> Result<bool, String> {
    let sdk = handle().ok_or_else(|| "the SDK is not installed".to_owned())?;
    let limit = super::actions::PAGE;
    sdk.ensure_page(kind, None, limit, 0)
        .await
        .map_err(|error| error.to_string())
}
