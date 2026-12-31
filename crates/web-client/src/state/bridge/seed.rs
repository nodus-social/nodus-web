//! Adopt the page the SSR host already painted.
//!
//! The server fetches the first page of the home timeline, paints it, and writes the same
//! statuses into a JSON island. Reading that island before the app mounts is what removes
//! the last spinner: by the time any component renders, the store already holds the page,
//! so `timeline::held` is true and `ensure` answers without a request.
//!
//! Nothing here is required for the app to work — a bundle served without the island (the
//! static deployment, a reload of a client-side route) simply starts cold, as before.

use nodus_client_core::model::{
    Account, Context, List, ProfilePostFilter, ProfilePostQuery, ProfilePostSort, Relationship,
    SearchResults, Status,
};
use nodus_client_sdk::page::{PageItems, PageKind};
use nodus_client_sdk::{Command, Timeline};
use nodus_route::route::ThreadTarget;
use nodus_web::shared::pagination::PageMeta;

use super::{handle, with_sdk};

static ADOPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// The island as it was painted, kept after the node holding it is replaced, for the
    /// screens that keep their own list rather than a page in the store.
    static PAINTED: std::cell::RefCell<Option<Island>> = const { std::cell::RefCell::new(None) };

    /// An island read before the SDK existed. `main` reads the island first (the mount
    /// replaces the node it lives in), but the SDK is installed during `bridge::init`,
    /// which runs later — so the parsed page waits here rather than panicking.
    static PENDING: std::cell::RefCell<Option<Island>> = const { std::cell::RefCell::new(None) };

    /// Thread context painted into a `/status/{id}` island, keyed by focal and route ids.
    static THREAD_CONTEXT: std::cell::RefCell<Option<(String, Option<String>, Context)>> =
        const { std::cell::RefCell::new(None) };
}

/// What the server writes into `#nodus-page`.
#[derive(Clone, Debug, serde::Deserialize)]
struct Island {
    /// A timeline ("home", "local", "federated") or a page kind ("notifications", …).
    #[serde(default)]
    which: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    statuses: Vec<Status>,
    /// Pinned posts painted into a profile island, when the paint fetched them.
    #[serde(default)]
    pinned_statuses: Option<Vec<Status>>,
    #[serde(default)]
    items: Option<serde_json::Value>,
    #[serde(default)]
    cursor: Option<String>,
    /// The question, when the island is a search answer.
    #[serde(default)]
    query: Option<String>,
    /// Focal status when the island carries a `/status/{id}` thread.
    #[serde(default)]
    status: Option<Status>,
    /// Ancestors and descendants when the island carries a `/status/{id}` thread.
    #[serde(default)]
    context: Option<Context>,
    /// Account when the island carries an `/accounts/{id}` profile.
    #[serde(default)]
    account: Option<Account>,
    /// The viewer's relationship to that account, as the one profile answer carried it.
    #[serde(default)]
    relationship: Option<Relationship>,
    /// Whether the profile or thread still has background backfill queued.
    #[serde(default)]
    backfill_pending: bool,
    /// The first older-replies cursor a thread island carried (`context.next`).
    #[serde(default)]
    context_next: Option<String>,
    /// Source host for remote thread or `public_account` islands.
    #[serde(default)]
    host: Option<String>,
    /// Route status id when a remote thread's URL id differs from `status.id`.
    #[serde(default)]
    route_id: Option<String>,
    /// Route handle or id segment for `public_account` islands.
    #[serde(default)]
    segment: Option<String>,
    /// Active profile tab when the island carries an `account` or `public_account` page.
    #[serde(default)]
    tab: Option<String>,
}

/// The page the island carries, when it is one of the lists a screen reads from the store.
///
/// The server paints these the same way it paints a timeline, so a reader who arrives on
/// `/notifications` should not watch the client fetch the page they are already looking at.
fn page_of(island: &Island) -> Option<(PageKind, PageItems)> {
    let values = island.items.as_ref()?.as_array()?.clone();
    Some(match island.kind.as_str() {
        "notifications" => (
            PageKind::Notifications,
            PageItems::Notifications(parse_typed(&values)),
        ),
        "conversations" => (
            PageKind::Conversations,
            PageItems::Conversations(parse_typed(&values)),
        ),
        "favourites" => (
            PageKind::Favourites,
            PageItems::Statuses(parse_typed(&values)),
        ),
        "bookmarks" => (
            PageKind::Bookmarks,
            PageItems::Statuses(parse_typed(&values)),
        ),
        "scheduled" => (
            PageKind::Scheduled,
            PageItems::Scheduled(parse_typed(&values)),
        ),
        "directory" => (
            PageKind::Directory(true),
            PageItems::Accounts(parse_typed(&values)),
        ),
        "search" => {
            let query = island.query.clone()?;
            let results: SearchResults = serde_json::from_value(island.items.clone()?).ok()?;
            (
                PageKind::Search(query),
                PageItems::Search(Box::new(results)),
            )
        }
        _ => return None,
    })
}

/// Deserialise a JSON array into a typed list, dropping what does not fit.
///
/// A page is worth adopting even when one item changed shape between the server's build and
/// this one; an island that cannot be read is a cold start, not a broken screen.
fn parse_typed<T: serde::de::DeserializeOwned>(items: &[serde_json::Value]) -> Vec<T> {
    items
        .iter()
        .filter_map(|item| serde_json::from_value(item.clone()).ok())
        .collect()
}

/// Read the island, if this document has one, and put its page in the store.
///
/// Called from `main` before the mount, because the island lives inside the node the mount
/// replaces. Idempotent: the island can only be adopted once.
pub fn install() {
    if ADOPTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Some(element) = document.get_element_by_id("nodus-page") else {
        return;
    };
    let Some(text) = element.text_content() else {
        return;
    };
    let Ok(island) = serde_json::from_str::<Island>(&text) else {
        // A malformed island is a server bug, and the app still works without it: the
        // client fetches the page it could not adopt.
        web_sys::console::warn_1(&"nodus: could not read the server-painted page".into());
        return;
    };
    PAINTED.with(|painted| *painted.borrow_mut() = Some(island.clone()));
    let usable = if island.kind.is_empty() {
        !island.statuses.is_empty() && timeline_for(&island.which).is_some()
    } else if island.kind == "thread" {
        island.status.is_some()
    } else if island.kind == "account" || island.kind == "public_account" {
        island.account.is_some()
    } else {
        page_of(&island).is_some()
    };
    if !usable {
        return;
    }
    if handle().is_some() {
        adopt(island);
    } else {
        PENDING.with(|pending| *pending.borrow_mut() = Some(island));
    }
}

/// The lists the server painted, when this document is a `/lists` one.
///
/// The lists screen keeps its own `Vec` (the store's pages are keyed by `PageKind`, and a
/// list has no page of its own), so it reads the painted island directly instead of asking
/// the instance for what is already on screen.
#[must_use]
pub fn lists() -> Option<Vec<List>> {
    let island = PAINTED.with(|painted| painted.borrow().clone())?;
    if island.kind != "lists" {
        return None;
    }
    let items = island.items.as_ref()?.as_array()?.clone();
    Some(parse_typed(&items))
}

/// Adopts an island that was read before the SDK was installed.
pub fn adopt_pending() {
    let pending = PENDING.with(|pending| pending.borrow_mut().take());
    if let Some(island) = pending {
        adopt(island);
    }
}

/// The thread context painted into a `/status/{id}` island, when this document painted `id`.
#[must_use]
pub fn thread_context(id: &str) -> Option<Context> {
    let wanted = id.trim();
    THREAD_CONTEXT.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|(focal, route_id, _)| {
                focal.trim().eq_ignore_ascii_case(wanted)
                    || route_id
                        .as_deref()
                        .is_some_and(|route| route.trim().eq_ignore_ascii_case(wanted))
            })
            .map(|(_, _, context)| context.clone())
    })
}

/// The account painted into an `/accounts/{id}` island, when this document painted `id`.
///
/// The island is kept as the server wrote it while `adopt` sanitizes the copy it puts in
/// the store, so the account read from the paint is sanitized here too: both paths render
/// the same fields.
#[must_use]
pub fn painted_account(id: &str) -> Option<Account> {
    PAINTED.with(|painted| {
        let painted = painted.borrow();
        let island = painted.as_ref()?;
        if island.kind != "account" || island.account.as_ref()?.id != id {
            return None;
        }
        let mut account = island.account.clone()?;
        nodus_ui::html::sanitize_account(&mut account);
        Some(account)
    })
}

/// The account painted into an `/accounts/{id}` island, matched by handle.
#[must_use]
pub fn painted_account_by_handle(
    host: &str,
    name: &str,
    local_host: Option<&str>,
) -> Option<Account> {
    let wanted_host = host.trim().to_ascii_lowercase();
    let wanted_name = name.trim().trim_start_matches('@').to_ascii_lowercase();
    if wanted_host.is_empty() || wanted_name.is_empty() {
        return None;
    }
    let wanted_full = format!("{wanted_name}@{wanted_host}");
    let local_matches = local_host.is_some_and(|mine| {
        mine.trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .split(':')
            .next()
            .unwrap_or("")
            .eq_ignore_ascii_case(&wanted_host)
    });
    PAINTED.with(|painted| {
        let painted = painted.borrow();
        let island = painted.as_ref()?;
        if island.kind != "account" {
            return None;
        }
        let candidate = island.account.as_ref()?;
        let norm = candidate
            .acct
            .trim()
            .trim_start_matches('@')
            .to_ascii_lowercase();
        if norm == wanted_full || (local_matches && !norm.contains('@') && norm == wanted_name) {
            let mut account = candidate.clone();
            nodus_ui::html::sanitize_account(&mut account);
            return Some(account);
        }
        None
    })
}

/// A status painted into a `/status/{id}` island (or embedded in it as a quote/boost).
#[must_use]
pub fn painted_status(id: &str) -> Option<Status> {
    let trimmed = id.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let matches = |s: &Status| -> bool {
        s.id.trim().eq_ignore_ascii_case(trimmed)
            || s.url.as_deref().is_some_and(|u| {
                u.trim_end_matches('/')
                    .eq_ignore_ascii_case(&format!("/{trimmed}"))
                    || u.trim_end_matches('/')
                        .to_ascii_lowercase()
                        .ends_with(&format!("/{}", trimmed.to_ascii_lowercase()))
            })
    };
    let find_in = |root: &Status| -> Option<Status> {
        if matches(root) {
            return Some(root.clone());
        }
        if let Some(reblog) = root.reblog.as_deref() {
            if matches(reblog) {
                return Some(reblog.clone());
            }
            if let Some(quote) = reblog.quote.as_deref() {
                if matches(quote) {
                    return Some(quote.clone());
                }
            }
        }
        if let Some(quote) = root.quote.as_deref() {
            if matches(quote) {
                return Some(quote.clone());
            }
        }
        None
    };
    PAINTED.with(|painted| {
        let painted = painted.borrow();
        let island = painted.as_ref()?;
        let route_matches = || {
            island
                .route_id
                .as_deref()
                .is_some_and(|route| route.trim().eq_ignore_ascii_case(trimmed))
        };
        let mut found = island
            .status
            .as_ref()
            .filter(|root| route_matches() || find_in(root).is_some())
            .cloned()
            .and_then(|root| {
                if route_matches() {
                    Some(root)
                } else {
                    find_in(&root)
                }
            })
            .or_else(|| island.statuses.iter().find_map(find_in))
            .or_else(|| {
                island.context.as_ref().and_then(|ctx| {
                    ctx.ancestors
                        .iter()
                        .chain(ctx.descendants.iter())
                        .find_map(find_in)
                })
            })?;
        nodus_ui::html::sanitize_status(&mut found);
        Some(found)
    })
}

/// The relationship painted into an `/accounts/{id}` island, when this document painted `id`.
///
/// The profile effect asks the runtime for the account and the relationship; answering both
/// from the paint is what keeps hydration from re-reading a profile the HTML already shows.
/// `None` (no island, a public page, or a server that could not read one) leaves the effect
/// to fetch, exactly as before.
#[must_use]
pub fn painted_relationship(id: &str) -> Option<Relationship> {
    PAINTED.with(|painted| {
        let painted = painted.borrow();
        let island = painted.as_ref()?;
        if island.kind != "account" || island.account.as_ref()?.id != id {
            return None;
        }
        island.relationship.clone()
    })
}

/// The store's name for the page the server painted.
///
/// Only the timelines share one island shape; the other screens carry their own lists and
/// are still fetched after the mount. `None` means "this island is not one I can adopt".
fn timeline_for(which: &str) -> Option<Timeline> {
    match which {
        "home" => Some(Timeline::Home),
        "local" => Some(Timeline::Local),
        "federated" => Some(Timeline::Federated),
        _ => None,
    }
}

fn sanitize_page_items(items: &mut PageItems) {
    match items {
        PageItems::Notifications(list) => {
            for item in list {
                nodus_ui::html::sanitize_notification(item);
            }
        }
        PageItems::Conversations(list) => {
            for item in list {
                nodus_ui::html::sanitize_conversation(item);
            }
        }
        PageItems::Statuses(list) => {
            for status in list {
                nodus_ui::html::sanitize_status(status);
            }
        }
        PageItems::Accounts(list) => {
            for account in list {
                nodus_ui::html::sanitize_account(account);
            }
        }
        PageItems::Search(results) => {
            nodus_ui::html::sanitize_search_results(results);
        }
        _ => {}
    }
}

#[cfg(test)]
pub(crate) fn paint_for_test(json: &str) {
    let island = serde_json::from_str::<Island>(json).expect("a test island is valid JSON");
    PAINTED.with(|painted| *painted.borrow_mut() = Some(island));
}

fn adopt(mut island: Island) {
    if island.kind == "thread" {
        let thread_meta = PageMeta {
            next: island.context_next.take(),
            backfill_pending: island.backfill_pending,
        };
        if let Some(mut status) = island.status.take() {
            nodus_ui::html::sanitize_status(&mut status);
            let mut context = island.context.take().unwrap_or_default();
            for ancestor in &mut context.ancestors {
                nodus_ui::html::sanitize_status(ancestor);
            }
            for descendant in &mut context.descendants {
                nodus_ui::html::sanitize_status(descendant);
            }
            let id = status.id.clone();
            let route_id = island.route_id.take();
            if let Some(host) = island.host.as_deref() {
                crate::state::runtime::seed_public_status(host, route_id.as_deref(), &status);
                for s in context.ancestors.iter().chain(context.descendants.iter()) {
                    crate::state::runtime::seed_public_status(host, None, s);
                }
                let public_id = route_id.clone().unwrap_or_else(|| id.clone());
                super::dynamic::remember_thread_meta(
                    &ThreadTarget::Public {
                        host: host.to_owned(),
                        id: public_id,
                    },
                    thread_meta.clone(),
                );
            }
            let mut statuses =
                Vec::with_capacity(1 + context.ancestors.len() + context.descendants.len());
            statuses.extend(context.ancestors.iter().cloned());
            statuses.push(status);
            statuses.extend(context.descendants.iter().cloned());
            THREAD_CONTEXT.with(|slot| *slot.borrow_mut() = Some((id.clone(), route_id, context)));
            super::dynamic::remember_thread_meta(&ThreadTarget::Session(id), thread_meta);
            with_sdk(|sdk| sdk.dispatch(Command::StatusesUpserted { statuses }));
        }
        return;
    }
    if island.kind == "public_account" {
        if let Some(mut account) = island.account.take() {
            nodus_ui::html::sanitize_account(&mut account);
            let host = island.host.unwrap_or_default();
            let segment = island.segment.unwrap_or_else(|| account.id.clone());
            let is_media = island.tab.as_deref() == Some("media");
            for status in &mut island.statuses {
                nodus_ui::html::sanitize_status(status);
            }
            if let Some(pinned) = island.pinned_statuses.as_mut() {
                for status in pinned {
                    nodus_ui::html::sanitize_status(status);
                }
            }
            let pinned_statuses = island.pinned_statuses.take();
            if is_media && !host.trim().is_empty() {
                for status in &island.statuses {
                    crate::state::runtime::seed_public_status(&host, None, status);
                }
            }
            crate::state::runtime::seed_public_account(
                &host,
                &segment,
                account.clone(),
                if is_media {
                    None
                } else {
                    Some(island.statuses.clone())
                },
                pinned_statuses.clone(),
            );
            crate::state::runtime::seed_public_account_meta(
                &host,
                &segment,
                &account,
                PageMeta {
                    next: island.cursor.clone(),
                    backfill_pending: island.backfill_pending,
                },
            );
            let account_id = account.id.clone();
            with_sdk(|sdk| {
                sdk.dispatch(Command::AccountsUpserted {
                    accounts: vec![account],
                });
                if !island.statuses.is_empty() {
                    sdk.dispatch(Command::StatusesUpserted {
                        statuses: island.statuses,
                    });
                }
                if let Some(pinned) = pinned_statuses {
                    sdk.adopt_items(
                        PageKind::AccountStatuses(account_id, ProfilePostQuery::pinned()),
                        PageItems::Statuses(pinned),
                        None,
                    );
                }
            });
        }
        return;
    }
    if island.kind == "account" {
        if let Some(mut account) = island.account.take() {
            nodus_ui::html::sanitize_account(&mut account);
            let id = account.id.clone();
            let is_media = island.tab.as_deref() == Some("media");
            for status in &mut island.statuses {
                nodus_ui::html::sanitize_status(status);
            }
            if let Some(pinned) = island.pinned_statuses.as_mut() {
                for status in pinned {
                    nodus_ui::html::sanitize_status(status);
                }
            }
            let pinned_statuses = island.pinned_statuses.take();
            super::dynamic::remember_account_pending(&id, island.backfill_pending);
            with_sdk(|sdk| {
                sdk.dispatch(Command::AccountsUpserted {
                    accounts: vec![account],
                });
                if is_media {
                    sdk.adopt_items(
                        PageKind::AccountStatuses(
                            id.clone(),
                            ProfilePostQuery {
                                filter: ProfilePostFilter::MediaOnly,
                                sort: ProfilePostSort::Newest,
                                pinned: false,
                            },
                        ),
                        PageItems::Statuses(island.statuses),
                        island.cursor,
                    );
                } else {
                    sdk.adopt_page(
                        Timeline::Account(id.clone()),
                        None,
                        island.statuses,
                        island.cursor,
                    );
                }
                if let Some(pinned) = pinned_statuses {
                    sdk.adopt_items(
                        PageKind::AccountStatuses(id, ProfilePostQuery::pinned()),
                        PageItems::Statuses(pinned),
                        None,
                    );
                }
            });
        }
        return;
    }
    if !island.kind.is_empty() {
        if let Some((kind, mut items)) = page_of(&island) {
            sanitize_page_items(&mut items);
            with_sdk(|sdk| sdk.adopt_items(kind, items, island.cursor));
        }
        return;
    }
    let Some(which) = timeline_for(&island.which) else {
        return;
    };
    for status in &mut island.statuses {
        nodus_ui::html::sanitize_status(status);
    }
    with_sdk(|sdk| {
        sdk.adopt_page(which, None, island.statuses, island.cursor);
    });
}

#[cfg(test)]
mod tests {
    use super::Island;

    #[test]
    fn a_public_account_island_without_a_cursor_defaults_to_an_idle_page() {
        let island: Island =
            serde_json::from_str(r#"{"kind":"public_account"}"#).expect("a minimal island decodes");
        assert_eq!(island.cursor, None);
        assert!(!island.backfill_pending);
    }

    #[test]
    fn a_public_account_island_keeps_its_cursor_and_pending_flag() {
        let island: Island = serde_json::from_str(
            r#"{"kind":"public_account","cursor":"80","backfill_pending":true}"#,
        )
        .expect("an island with paging metadata decodes");
        assert_eq!(island.cursor.as_deref(), Some("80"));
        assert!(island.backfill_pending);
    }
}
