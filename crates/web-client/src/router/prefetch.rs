//! Core-first pre-navigation prefetch for CSR route transitions.
//!
//! When a reader clicks an internal link whose core entity (focal post, profile header,
//! or first timeline/page slice) is already cached, navigation commits synchronously in
//! the same frame. When it is cold, we fetch *only* that core entity (bounded by a short
//! timeout) before swapping the route, so the destination mounts complete with no blank
//! "Loading…" screen. Secondary data (replies, graphs, pagination) still loads in the
//! background once the core screen is visible.

use std::time::Duration;

use leptos::prelude::GetUntracked;
use nodus_client_sdk::Command;
use nodus_client_sdk::Timeline;
use nodus_client_sdk::page::PageKind;

use crate::shared::router::Route;
use crate::state::bridge::{
    actions, ensure_posts_loaded, notifications, pages, patience, timeline, with_sdk,
};
use crate::state::runtime;

const PREFETCH_TIMEOUT: Duration = Duration::from_millis(2500);

fn is_signed_in() -> bool {
    crate::state::bridge::session_identity().is_some()
}

fn split_account(rest: &str) -> (Option<String>, String) {
    match rest.split_once('/') {
        Some((host, seg)) => (Some(host.trim().to_owned()), seg.trim().to_owned()),
        None => (
            crate::state::bridge::session::remembered_host()
                .or_else(|| runtime::runtime().public_host()),
            rest.trim().to_owned(),
        ),
    }
}

fn is_local_host(host: &str) -> bool {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return true;
    }
    crate::state::bridge::session_host()
        .is_some_and(|session_host| nodus_ui::links::same_host(&session_host, trimmed))
}

/// Whether `to`'s core content is already in memory and ready to render synchronously.
pub(super) fn is_core_ready(to: &Route) -> bool {
    let rt = runtime::runtime();
    match to {
        Route::Thread { host, id } => {
            if host.trim().is_empty() && !is_signed_in() {
                return true;
            }
            let effective_host = if host.trim().is_empty() {
                crate::state::bridge::session::remembered_host().unwrap_or_default()
            } else {
                host.clone()
            };
            rt.status(id).is_some() || rt.public_status(&effective_host, id).is_some()
        }
        Route::Account(rest) | Route::AccountTab { id: rest, .. } => {
            let (Some(host), seg) = split_account(rest) else {
                return true;
            };
            if host.is_empty() || seg.is_empty() {
                return true;
            }
            rt.public_account(&host, &seg).is_some()
                || rt.account(&seg).is_some()
                || rt.account_by_handle(&host, &seg).is_some()
        }
        Route::Home => !is_signed_in() || timeline::held(Timeline::Home, None),
        Route::Local => !is_signed_in() || timeline::held(Timeline::Local, None),
        Route::Federated => !is_signed_in() || timeline::held(Timeline::Federated, None),
        Route::Tag(name) => !is_signed_in() || timeline::held(Timeline::Tag, Some(name.as_str())),
        Route::List(id) => !is_signed_in() || timeline::held(Timeline::List(id.clone()), None),
        Route::Messages => !is_signed_in() || pages::read(&PageKind::Conversations).is_some(),
        Route::Saved(shelf) => {
            let kind = if shelf == "bookmarks" {
                PageKind::Bookmarks
            } else {
                PageKind::Favourites
            };
            !is_signed_in() || pages::read(&kind).is_some()
        }
        Route::Scheduled => !is_signed_in() || pages::read(&PageKind::Scheduled).is_some(),
        Route::Directory => !is_signed_in() || pages::read(&PageKind::Directory(true)).is_some(),
        Route::Notifications => !is_signed_in() || notifications::loaded().get_untracked(),
        Route::Feed => !is_signed_in() || !with_sdk(|sdk| sdk.state().posts.get().items.is_empty()),
        _ => true,
    }
}

/// Fetches only the core entity for `to`, bounded by [`PREFETCH_TIMEOUT`].
pub(super) async fn prefetch_core(to: &Route) {
    let _ = patience(fetch_inner(to), PREFETCH_TIMEOUT).await;
}

async fn fetch_inner(to: &Route) {
    match to {
        Route::Thread { host, id } => {
            let effective_host = if host.trim().is_empty() {
                crate::state::bridge::session::remembered_host().unwrap_or_default()
            } else {
                host.clone()
            };
            if is_signed_in() && is_local_host(&effective_host) {
                if let Ok(found) = actions::status(id).await {
                    runtime::cache_status_for_nav(None, id, &found);
                    timeline::upsert(vec![found]);
                }
            } else if !effective_host.is_empty()
                && let Ok(found) = crate::public::status(&effective_host, id).await
            {
                runtime::cache_status_for_nav(Some(&effective_host), id, &found);
            }
        }
        Route::Account(rest) | Route::AccountTab { id: rest, .. } => {
            let (Some(host), seg) = split_account(rest) else {
                return;
            };
            if seg.is_empty() {
                return;
            }
            if is_signed_in() && is_local_host(&host) {
                if let Ok(found) = actions::account(&seg).await {
                    runtime::cache_account_for_nav(&host, &seg, &found);
                    with_sdk(|sdk| {
                        sdk.dispatch(Command::AccountsUpserted {
                            accounts: vec![found],
                        });
                    });
                    return;
                }
            }
            if !host.is_empty()
                && let Ok(found) = crate::public::account(&host, &seg).await
            {
                runtime::cache_account_for_nav(&host, &seg, &found);
            }
        }
        Route::Home if is_signed_in() => {
            let _ = timeline::ensure(Timeline::Home, None, None).await;
        }
        Route::Local if is_signed_in() => {
            let _ = timeline::ensure(Timeline::Local, None, None).await;
        }
        Route::Federated if is_signed_in() => {
            let _ = timeline::ensure(Timeline::Federated, None, None).await;
        }
        Route::Tag(name) if is_signed_in() => {
            let _ = timeline::ensure(Timeline::Tag, Some(name.clone()), None).await;
        }
        Route::List(id) if is_signed_in() => {
            let _ = timeline::ensure(Timeline::List(id.clone()), None, None).await;
        }
        Route::Messages if is_signed_in() => {
            let _ = pages::ensure(PageKind::Conversations).await;
        }
        Route::Saved(shelf) if is_signed_in() => {
            let kind = if shelf == "bookmarks" {
                PageKind::Bookmarks
            } else {
                PageKind::Favourites
            };
            let _ = pages::ensure(kind).await;
        }
        Route::Scheduled if is_signed_in() => {
            let _ = pages::ensure(PageKind::Scheduled).await;
        }
        Route::Directory if is_signed_in() => {
            let _ = pages::ensure(PageKind::Directory(true)).await;
        }
        Route::Notifications if is_signed_in() => {
            notifications::ensure_loaded_async().await;
        }
        Route::Feed
            if is_signed_in() && crate::state::bridge::feature("feed_accounts").get_untracked() =>
        {
            ensure_posts_loaded().await;
        }
        _ => {}
    }
}
