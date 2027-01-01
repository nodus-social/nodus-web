//! Paged reads that carry the Nodus backfill headers.
//!
//! The SDK's Mastodon client keeps the `Link` cursor but not `X-Nodus-Backfill`, and
//! `/api/v1/statuses/{id}/context` has no page cursor in the SDK's `Context` model. These
//! reads therefore go to the account's own instance directly, parse both headers and keep
//! the metadata beside the store; the SDK still owns the statuses and timelines.

use std::cell::RefCell;
use std::collections::HashMap;

use gloo_net::http::Request;
use nodus_client_core::InstanceApi;
use nodus_client_core::model::{Context, PageParams, Status};
use nodus_client_sdk::protocol::Protocol;
use nodus_route::route::{ThreadSlice, ThreadTarget};
use nodus_web::shared::pagination::PageMeta;
use serde::de::DeserializeOwned;
use url::Url;

use super::{actions::PAGE, instance_transport, misskey, provider, session_token};

thread_local! {
    /// The cursor and pending state of each thread the reader opened.
    static THREAD_META: RefCell<HashMap<String, PageMeta>> = RefCell::new(HashMap::new());
    /// Whether each account's posts still have background history queued.
    static ACCOUNT_PENDING: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

fn thread_key(target: &ThreadTarget) -> String {
    match target {
        ThreadTarget::Session(id) => format!("session|{}", id.trim().to_ascii_lowercase()),
        ThreadTarget::Public { host, id } => format!(
            "public|{}|{}",
            host.trim().to_ascii_lowercase(),
            id.trim().to_ascii_lowercase()
        ),
    }
}

/// Records what a thread read said about its continuation.
pub fn remember_thread_meta(target: &ThreadTarget, meta: PageMeta) {
    THREAD_META.with_borrow_mut(|held| {
        held.insert(thread_key(target), meta);
    });
}

/// The last known continuation state for one thread.
pub fn thread_meta(target: &ThreadTarget) -> PageMeta {
    THREAD_META.with_borrow(|held| held.get(&thread_key(target)).cloned().unwrap_or_default())
}

/// Records whether an account's post list still has background backfill queued.
///
/// Returns `true` when the stored value actually changed (including absent → `pending`).
pub fn remember_account_pending(account_id: &str, pending: bool) -> bool {
    let (changed, visible_change) = ACCOUNT_PENDING.with_borrow_mut(|held| {
        let previous = held.insert(account_id.to_owned(), pending);
        (
            previous != Some(pending),
            previous.unwrap_or(false) != pending,
        )
    });
    if visible_change {
        super::schedule_repaint();
    }
    changed
}

/// Whether an account's post list last reported pending backfill.
pub fn account_pending(account_id: &str) -> bool {
    ACCOUNT_PENDING.with_borrow(|held| held.get(account_id).copied().unwrap_or(false))
}

/// Marks every tracked thread for `focal_id` as no longer waiting on background backfill.
///
/// The sync topic names only the focal id, while the metadata cache keys a session thread
/// by `session|<id>` and a public thread by `public|<host>|<id>`; matching the trailing id
/// clears both views for the same post.
///
/// Returns `true` when an entry was actually pending and changed.
pub fn mark_thread_backfill_done(focal_id: &str) -> bool {
    let wanted = focal_id.trim();
    if wanted.is_empty() {
        return false;
    }
    let changed = THREAD_META.with_borrow_mut(|held| {
        let mut changed = false;
        for (key, meta) in held.iter_mut() {
            let matches = key
                .rsplit('|')
                .next()
                .is_some_and(|id| id.eq_ignore_ascii_case(wanted));
            if matches && meta.backfill_pending {
                meta.backfill_pending = false;
                changed = true;
            }
        }
        changed
    });
    if changed {
        super::schedule_repaint();
    }
    changed
}

/// Loads one thread context window for either a session read or a public host read.
pub async fn thread_slice(
    target: &ThreadTarget,
    cursor: Option<&str>,
) -> Result<ThreadSlice, String> {
    match target {
        ThreadTarget::Session(id) => session_slice(id, cursor).await,
        ThreadTarget::Public { host, id } => public_slice(host, id, cursor).await,
    }
}

async fn session_slice(id: &str, cursor: Option<&str>) -> Result<ThreadSlice, String> {
    if provider::ensure().await == Protocol::Misskey {
        // Misskey's context has no cursor or backfill header; keep the old whole-thread read.
        if cursor.is_some() {
            return Ok(ThreadSlice::default());
        }
        let bridge =
            misskey::current().ok_or_else(|| "Misskey bridge is not installed".to_owned())?;
        let context = bridge
            .status_context(id)
            .await
            .map_err(|error| error.to_string())?;
        let meta = PageMeta::default();
        remember_thread_meta(&ThreadTarget::Session(id.to_owned()), meta.clone());
        return Ok(ThreadSlice {
            ancestors: context.ancestors,
            descendants: context.descendants,
            meta,
        });
    }
    let transport = instance_transport().ok_or_else(|| "Not signed in.".to_owned())?;
    let token = session_token().ok_or_else(|| "Not signed in.".to_owned())?;
    let url = transport
        .page_url_segments(
            &["api", "v1", "statuses", id, "context"],
            &page_params(cursor),
        )
        .map_err(|error| error.to_string())?;
    let (context, meta) = fetch::<Context>(&url, &token).await?;
    remember_thread_meta(&ThreadTarget::Session(id.to_owned()), meta.clone());
    Ok(ThreadSlice {
        ancestors: context.ancestors,
        descendants: context.descendants,
        meta,
    })
}

async fn public_slice(host: &str, id: &str, cursor: Option<&str>) -> Result<ThreadSlice, String> {
    let (context, meta) = crate::public::context_page(host, id, cursor)
        .await
        .map_err(|error| error.message())?;
    remember_thread_meta(
        &ThreadTarget::Public {
            host: host.to_owned(),
            id: id.to_owned(),
        },
        meta.clone(),
    );
    Ok(ThreadSlice {
        ancestors: context.ancestors,
        descendants: context.descendants,
        meta,
    })
}

/// Loads one page of an account's posts from the session's instance, with its backfill headers.
pub async fn account_statuses_page(
    account_id: &str,
    cursor: Option<&str>,
) -> Result<(Vec<Status>, PageMeta), String> {
    let transport = instance_transport().ok_or_else(|| "Not signed in.".to_owned())?;
    let token = session_token().ok_or_else(|| "Not signed in.".to_owned())?;
    let url = transport
        .page_url_segments(
            &["api", "v1", "accounts", account_id, "statuses"],
            &page_params(cursor),
        )
        .map_err(|error| error.to_string())?;
    let (statuses, meta) = fetch::<Vec<Status>>(&url, &token).await?;
    remember_account_pending(account_id, meta.backfill_pending);
    Ok((statuses, meta))
}

fn page_params(cursor: Option<&str>) -> PageParams {
    let mut params = PageParams::first(PAGE);
    if let Some(max_id) = cursor {
        params.max_id = Some(max_id.to_owned());
    }
    params
}

/// One GET whose answer also carries the pagination and backfill headers.
async fn fetch<T: DeserializeOwned>(url: &Url, token: &str) -> Result<(T, PageMeta), String> {
    let request = Request::get(url.as_str())
        .header("authorization", &format!("Bearer {token}"))
        .build()
        .map_err(|error| error.to_string())?;
    let response = request.send().await.map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(format!("The instance answered {}.", response.status()));
    }
    let link = response.headers().get("link");
    let backfill = response.headers().get("x-nodus-backfill");
    let meta = PageMeta::from_headers(link.as_deref(), backfill.as_deref());
    let body = response.text().await.map_err(|error| error.to_string())?;
    let value = serde_json::from_str(&body)
        .map_err(|error| format!("The instance sent a page this client cannot read: {error}"))?;
    Ok((value, meta))
}
