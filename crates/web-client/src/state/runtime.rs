//! The browser side of the shared route renderer.
//!
//! Reads come from the SDK store through the bridge; writes happen only when the route
//! asks for a page that is missing or stale. The renderer never talks to the SDK.

use std::sync::Arc;

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{
    Account, Context, FollowListQuery, ProfilePostQuery, Relationship, Status, Tag,
};
use nodus_client_sdk::page::{PageEntry, PageKind};
use nodus_client_sdk::{Command, Timeline};
use nodus_pages::pages::settings::nav::SettingsSection;
use nodus_route::route::live;
use nodus_route::route::{
    Action, ActionResult, Runtime, SessionView, ThreadSlice, ThreadTarget, TimelineKind,
    TimelineReply,
};
use nodus_web::shared::pagination::PageMeta;
use nodus_web::shared::router::Route;

use crate::state::bridge::{actions, dispatch, pages, revision, timeline, with_sdk};

/// One public account and, separately, the posts the reader has read for it.
///
/// `None` for the posts is "not read yet"; `Some(Vec::new())` is a genuinely empty
/// account, which must not be mistaken for a missing read and fetched again.
#[derive(Default, Clone)]
struct PublicAccount {
    account: Option<Account>,
    statuses: Option<Vec<Status>>,
    pinned: Option<Vec<Status>>,
    meta: Option<PageMeta>,
}

type PublicEdgesMap =
    std::collections::HashMap<(String, String, bool), (Vec<Account>, Option<String>)>;

thread_local! {
    static LAST_PATH: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static PUBLIC_ACCOUNT: std::cell::RefCell<
        std::collections::HashMap<(String, String), PublicAccount>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
    static PUBLIC_STATUS: std::cell::RefCell<
        std::collections::HashMap<String, Status>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
    static PUBLIC_EDGES: std::cell::RefCell<PublicEdgesMap> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn cache_public_account(host: &str, account: &Account) {
    let default_host = host.trim().to_ascii_lowercase();
    let acct_norm = account
        .acct
        .trim()
        .trim_start_matches('@')
        .to_ascii_lowercase();
    let (name, acct_host) = match acct_norm.split_once('@') {
        Some((n, h)) if !h.is_empty() => (n.to_owned(), h.to_owned()),
        _ => (acct_norm.clone(), default_host.clone()),
    };
    PUBLIC_ACCOUNT.with(|cache| {
        let mut map = cache.borrow_mut();
        if !default_host.is_empty() {
            map.entry((default_host.clone(), account.id.clone()))
                .or_default()
                .account = Some(account.clone());
        }
        if !acct_host.is_empty() {
            map.entry((acct_host.clone(), account.id.clone()))
                .or_default()
                .account = Some(account.clone());
            if !name.is_empty() {
                map.entry((acct_host, name)).or_default().account = Some(account.clone());
            }
        }
    });
}

fn cache_public_status(host: &str, status: &Status) {
    cache_public_status_bounded(host, status, 0);
}

fn cache_public_status_bounded(host: &str, status: &Status, depth: u8) {
    cache_public_account(host, &status.account);
    PUBLIC_STATUS.with(|cache| {
        let mut map = cache.borrow_mut();
        if depth == 0 {
            map.insert(status.id.clone(), status.clone());
        } else {
            map.entry(status.id.clone())
                .or_insert_with(|| status.clone());
        }
    });
    if depth >= 3 {
        return;
    }
    if let Some(reblog) = status.reblog.as_deref() {
        cache_public_status_bounded(host, reblog, depth + 1);
    }
    if let Some(quote) = status.quote.as_deref() {
        cache_public_status_bounded(host, quote, depth + 1);
    }
}

pub(crate) fn seed_public_status(host: &str, alias_id: Option<&str>, status: &Status) {
    cache_public_status(host, status);
    if let Some(alias) = alias_id.map(str::trim).filter(|s| !s.is_empty()) {
        PUBLIC_STATUS.with(|cache| {
            cache.borrow_mut().insert(alias.to_owned(), status.clone());
        });
    }
}

fn account_cache_keys(host: &str, account: &Account) -> Vec<(String, String)> {
    let raw_host = host.trim();
    let default_host = raw_host.to_ascii_lowercase();
    let acct_norm = account
        .acct
        .trim()
        .trim_start_matches('@')
        .to_ascii_lowercase();
    let (local_name, acct_host) = match acct_norm.split_once('@') {
        Some((n, h)) if !h.is_empty() => (n.to_owned(), h.to_owned()),
        _ => (acct_norm, default_host.clone()),
    };
    let mut keys = Vec::new();
    let mut push = |h: &str, k: &str| {
        if !h.is_empty() && !k.is_empty() {
            let pair = (h.to_owned(), k.to_owned());
            if !keys.contains(&pair) {
                keys.push(pair);
            }
        }
    };
    push(raw_host, &account.id);
    push(&default_host, &account.id);
    push(raw_host, &local_name);
    push(&default_host, &local_name);
    push(&acct_host, &account.id);
    push(&acct_host, &local_name);
    keys
}

fn normalized_host(host: &str) -> String {
    host.trim().to_ascii_lowercase()
}

fn normalized_account_segment(segment: &str) -> String {
    segment.trim().trim_start_matches('@').to_ascii_lowercase()
}

/// Whether one cached public-account entry answers the route's host and id.
///
/// A route may name the account by its original handle casing (`Colon_BR`), while SSR
/// seeding, account lookups, and status pages store it by lowercase handle and by account
/// id. Matching all four spellings here is what keeps those paths from missing each other.
fn public_account_entry_matches(
    key: &(String, String),
    entry: &PublicAccount,
    host: &str,
    id: &str,
) -> bool {
    let wanted_host = normalized_host(host);
    let wanted_segment = id.trim().trim_start_matches('@');
    let wanted_id = normalized_account_segment(wanted_segment);
    if wanted_id.is_empty() {
        return false;
    }
    let key_host_matches =
        wanted_host.is_empty() || key.0.trim().eq_ignore_ascii_case(&wanted_host);
    if key_host_matches
        && key
            .1
            .trim()
            .trim_start_matches('@')
            .eq_ignore_ascii_case(&wanted_id)
    {
        return true;
    }
    let Some(account) = entry.account.as_ref() else {
        return false;
    };
    let acct = account.acct.trim().trim_start_matches('@');
    let (name, acct_host) = match acct.split_once('@') {
        Some((name, host)) => (name.trim(), Some(host.trim())),
        None => (acct.trim(), None),
    };
    let host_matches = wanted_host.is_empty()
        || key_host_matches
        || acct_host.is_some_and(|held| held.eq_ignore_ascii_case(&wanted_host));
    if !host_matches {
        return false;
    }
    account.id.trim().eq_ignore_ascii_case(wanted_segment)
        || acct.eq_ignore_ascii_case(wanted_segment)
        || name.eq_ignore_ascii_case(&wanted_id)
        || (!wanted_host.is_empty()
            && format!("{name}@{wanted_host}").eq_ignore_ascii_case(wanted_segment))
}

fn lookup_public_account<T>(
    host: &str,
    id: &str,
    pick: impl Fn(&PublicAccount) -> Option<T>,
) -> Option<T> {
    PUBLIC_ACCOUNT.with(|cache| {
        let map = cache.borrow();
        if let Some(entry) = map.get(&(host.to_owned(), id.to_owned()))
            && let Some(value) = pick(entry)
        {
            return Some(value);
        }
        map.iter().find_map(|(key, entry)| {
            public_account_entry_matches(key, entry, host, id)
                .then(|| pick(entry))
                .flatten()
        })
    })
}

/// Every cache key that holds the account addressed by `host`/`id`, including the canonical
/// primary key even when it was not cached yet.
fn public_account_alias_keys(
    map: &std::collections::HashMap<(String, String), PublicAccount>,
    host: &str,
    id: &str,
) -> Vec<(String, String)> {
    let mut keys: Vec<(String, String)> = map
        .iter()
        .filter(|(key, entry)| public_account_entry_matches(key, entry, host, id))
        .map(|(key, _)| key.clone())
        .collect();
    let primary = (host.to_owned(), id.to_owned());
    if !keys.contains(&primary) {
        keys.push(primary);
    }
    if let Some(account) = keys
        .iter()
        .find_map(|key| map.get(key).and_then(|entry| entry.account.clone()))
    {
        for alias in account_cache_keys(host, &account) {
            if !keys.contains(&alias) {
                keys.push(alias);
            }
        }
        let acct_norm = normalized_account_segment(&account.acct);
        let (name, acct_host) = match acct_norm.split_once('@') {
            Some((name, host)) if !host.is_empty() => (name.to_owned(), Some(host.to_owned())),
            _ => (acct_norm, None),
        };
        let hosts = [normalized_host(host), acct_host.unwrap_or_default()];
        for map_key in map.keys() {
            let key_host = normalized_host(&map_key.0);
            let key_id = normalized_account_segment(&map_key.1);
            let belongs = hosts
                .iter()
                .any(|held| !held.is_empty() && held == &key_host)
                && (key_id == normalized_account_segment(&account.id) || key_id == name);
            if belongs && !keys.contains(map_key) {
                keys.push(map_key.clone());
            }
        }
        let lowered = (normalized_host(host), normalized_account_segment(id));
        if !lowered.0.is_empty() && !lowered.1.is_empty() && !keys.contains(&lowered) {
            keys.push(lowered);
        }
    }
    keys
}

fn public_account_id_for(host: &str, id: &str) -> Option<String> {
    lookup_public_account(host, id, |entry| {
        entry.account.as_ref().map(|account| account.id.clone())
    })
}

/// Merges one statuses page into every alias of a public account and derives its next cursor.
fn store_public_account_statuses(
    host: &str,
    id: &str,
    incoming: &[Status],
    meta: &PageMeta,
    keep_deeper_cursor: bool,
) -> bool {
    let mut changed = false;
    PUBLIC_ACCOUNT.with(|cache| {
        let mut map = cache.borrow_mut();
        let keys = public_account_alias_keys(&map, host, id);
        let previous_statuses = keys
            .iter()
            .find_map(|key| map.get(key).and_then(|entry| entry.statuses.clone()));
        let previous_meta = keys
            .iter()
            .find_map(|key| map.get(key).and_then(|entry| entry.meta.clone()));
        let mut merged = previous_statuses.unwrap_or_default();
        changed = live::merge_newest_statuses(&mut merged, incoming.to_vec());
        let previous_next = previous_meta.as_ref().and_then(|held| held.next.clone());
        let next = if keep_deeper_cursor
            && meta.backfill_pending
            && !incoming.is_empty()
            && previous_next.is_some()
        {
            previous_next
        } else {
            live::cursor_after_page(
                previous_next,
                meta.next.clone(),
                incoming.is_empty(),
                meta.backfill_pending,
            )
        };
        let new_meta = Some(PageMeta {
            next,
            backfill_pending: meta.backfill_pending,
        });
        if previous_meta != new_meta {
            changed = true;
        }
        for key in keys {
            let held = map.entry(key).or_default();
            held.statuses = Some(merged.clone());
            held.meta = new_meta.clone();
        }
    });
    changed
}

pub(crate) fn seed_public_account(
    host: &str,
    segment: &str,
    account: Account,
    statuses: Option<Vec<Status>>,
    pinned_statuses: Option<Vec<Status>>,
) {
    if !host.trim().is_empty() {
        cache_public_account(host, &account);
        if let Some(statuses) = statuses.as_ref() {
            for s in statuses {
                cache_public_status(host, s);
            }
        }
        if let Some(pinned) = pinned_statuses.as_ref() {
            for s in pinned {
                cache_public_status(host, s);
            }
        }
        let mut keys = account_cache_keys(host, &account);
        let segment_pair = (host.to_owned(), segment.to_owned());
        if !segment.trim().is_empty() && !keys.contains(&segment_pair) {
            keys.push(segment_pair);
        }
        PUBLIC_ACCOUNT.with(|cache| {
            let mut map = cache.borrow_mut();
            for key in keys {
                let entry = map.entry(key).or_default();
                entry.account = Some(account.clone());
                if let Some(statuses) = statuses.as_ref() {
                    entry.statuses = Some(statuses.clone());
                }
                if let Some(pinned) = pinned_statuses.as_ref() {
                    entry.pinned = Some(pinned.clone());
                }
            }
        });
    }
}

/// Stores the page metadata an SSR public-account island carried for every cache alias.
pub(crate) fn seed_public_account_meta(
    host: &str,
    segment: &str,
    account: &Account,
    meta: PageMeta,
) {
    if host.trim().is_empty() {
        return;
    }
    let mut keys = account_cache_keys(host, account);
    let segment_pair = (host.to_owned(), segment.to_owned());
    if !segment.trim().is_empty() && !keys.contains(&segment_pair) {
        keys.push(segment_pair);
    }
    PUBLIC_ACCOUNT.with(|cache| {
        let mut map = cache.borrow_mut();
        for key in keys {
            map.entry(key).or_default().meta = Some(meta.clone());
        }
    });
}

pub(crate) fn cache_status_for_nav(host: Option<&str>, alias_id: &str, status: &Status) {
    let host = host.unwrap_or_default().trim();
    if !host.is_empty() {
        seed_public_status(host, Some(alias_id), status);
    } else {
        PUBLIC_STATUS.with(|cache| {
            let mut map = cache.borrow_mut();
            map.insert(status.id.clone(), status.clone());
            if !alias_id.trim().is_empty() {
                map.insert(alias_id.trim().to_owned(), status.clone());
            }
        });
    }
}

pub(crate) fn cache_account_for_nav(host: &str, segment: &str, account: &Account) {
    if !host.trim().is_empty() {
        cache_public_account(host, account);
        PUBLIC_ACCOUNT.with(|cache| {
            let mut map = cache.borrow_mut();
            let keys = public_account_alias_keys(&map, host, segment);
            for key in keys {
                map.entry(key).or_default().account = Some(account.clone());
            }
        });
    }
}

pub(crate) fn find_public_status(id: &str) -> Option<Status> {
    let trimmed = id.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let suffix = format!("/{trimmed}");
    PUBLIC_STATUS.with(|cache| {
        let map = cache.borrow();
        map.get(trimmed)
            .cloned()
            .or_else(|| {
                map.iter().find_map(|(key, status)| {
                    (key.trim()
                        .trim_end_matches('/')
                        .eq_ignore_ascii_case(trimmed))
                    .then(|| status.clone())
                })
            })
            .or_else(|| {
                map.values()
                    .find(|s| {
                        s.id.trim().eq_ignore_ascii_case(trimmed)
                            || s.url.as_deref().is_some_and(|u| {
                                u.trim_end_matches('/').eq_ignore_ascii_case(&suffix)
                                    || u.trim_end_matches('/')
                                        .to_ascii_lowercase()
                                        .ends_with(&suffix.to_ascii_lowercase())
                            })
                    })
                    .cloned()
            })
    })
}

fn find_public_account_by_handle(host: &str, name: &str) -> Option<Account> {
    if normalized_host(host).is_empty() || normalized_account_segment(name).is_empty() {
        return None;
    }
    lookup_public_account(host, name, |entry| entry.account.clone())
}

/// Remembers the screen under a More page, so its section stays marked while the page is open.
pub fn remember_path(path: &str) {
    if path != Route::More.path() {
        LAST_PATH.with(|last| *last.borrow_mut() = path.to_owned());
    }
}

/// The live runtime both a signed-in and a signed-out tree use.
pub fn runtime() -> Arc<dyn Runtime> {
    Arc::new(ClientRuntime)
}

struct ClientRuntime;

impl Runtime for ClientRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::from(revision())
    }

    fn timeline(&self, kind: &TimelineKind) -> TimelineReply {
        let (which, tag) = which(kind);
        let (items, cursor) = timeline::read(which.clone(), tag.as_deref());
        TimelineReply {
            items,
            cursor,
            held: timeline::held(which, tag.as_deref()),
            unavailable: false,
        }
    }

    fn load_timeline(
        &self,
        kind: TimelineKind,
        cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        let (which, tag) = which(&kind);
        spawn_local(async move {
            done.try_run(timeline::ensure(which, tag, cursor).await.map(|_| ()));
        });
    }

    fn refresh_timeline(&self, kind: &TimelineKind, done: Callback<Result<(), String>>) {
        let (which, tag) = which(kind);
        spawn_local(async move {
            done.try_run(timeline::refresh(which, tag).await.map(|_| ()));
        });
    }

    fn revalidate_timeline(&self, kind: &TimelineKind) {
        let (which, tag) = which(kind);
        spawn_local(async move {
            let _ = timeline::ensure(which, tag, None).await;
        });
    }

    fn timeline_pending(&self, kind: &TimelineKind) -> bool {
        match kind {
            TimelineKind::Account(id) => crate::state::bridge::dynamic::account_pending(id),
            _ => false,
        }
    }

    fn watch_status_updates(&self, on_update: Callback<Status>) -> Option<Callback<()>> {
        let token = crate::state::bridge::stream::watch_updates(on_update);
        Some(Callback::new(move |()| {
            crate::state::bridge::stream::unwatch_updates(token);
        }))
    }

    fn watch_topic(&self, topic: &str, on_event: Callback<()>) -> Option<Callback<()>> {
        let guard = std::sync::Arc::new(std::sync::Mutex::new(Some(
            crate::state::bridge::client_sync::subscribe(
                topic.to_owned(),
                Callback::new(
                    move |event: crate::state::bridge::client_sync::ClientSyncEvent| {
                        if crate::state::bridge::client_sync::triggers_refresh(&event) {
                            let _ = on_event.try_run(());
                        }
                    },
                ),
            ),
        )));
        Some(Callback::new(move |()| {
            if let Ok(mut slot) = guard.lock() {
                drop(slot.take());
            }
        }))
    }

    fn append_timeline_status(&self, kind: &TimelineKind, status: Status) {
        if let TimelineKind::Account(id) = kind {
            timeline::append_status(Timeline::Account(id.clone()), None, status);
        }
    }

    fn load_tag(&self, name: String, done: Callback<Result<Option<Tag>, String>>) {
        spawn_local(async move {
            done.try_run(actions::tag(&name).await);
        });
    }

    fn follow_tag(&self, name: String, on: bool, done: Callback<Result<Option<Tag>, String>>) {
        spawn_local(async move {
            done.try_run(actions::follow_tag(&name, on).await);
        });
    }

    fn can_follow_tags(&self) -> bool {
        true
    }

    fn page(&self, kind: &PageKind) -> Option<PageEntry> {
        pages::read(kind)
    }

    fn load_page(
        &self,
        kind: PageKind,
        cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        spawn_local(async move {
            done.try_run(pages::ensure_after(kind, cursor).await.map(|_| ()));
        });
    }

    fn load_thread(
        &self,
        id: String,
        status: Callback<Result<Status, String>>,
        context: Callback<Result<Context, String>>,
    ) {
        let for_status = id.clone();
        spawn_local(async move {
            let result = actions::status(&for_status).await;
            if let Ok(found) = &result {
                timeline::upsert(vec![found.clone()]);
            }
            status.try_run(result);
        });
        spawn_local(async move {
            let result = actions::thread(&id).await;
            if let Ok(found) = &result {
                let mut all = found.ancestors.clone();
                all.extend(found.descendants.clone());
                timeline::upsert(all);
            }
            context.try_run(result);
        });
    }

    fn thread_meta(&self, target: &ThreadTarget) -> PageMeta {
        crate::state::bridge::dynamic::thread_meta(target)
    }

    fn scroll_restore_pending(&self) -> bool {
        crate::router::is_restoring_scroll()
    }

    fn reveal_thread_focal(&self) {
        use wasm_bindgen::JsCast as _;
        if crate::router::location_hash_is(crate::router::REPLY_HASH) {
            return;
        }
        spawn_local(async move {
            for _ in 0..40 {
                nodus_ui::script::next_frame().await;
                if crate::router::is_restoring_scroll() {
                    return;
                }
                let Some(window) = web_sys::window() else {
                    return;
                };
                let Some(document) = window.document() else {
                    return;
                };
                let Ok(Some(node)) =
                    document.query_selector("[data-thread-focal-frame], [data-thread-focal]")
                else {
                    continue;
                };
                let Some(element) = node.dyn_into::<web_sys::Element>().ok() else {
                    continue;
                };
                let rect = element.get_bounding_client_rect();
                let top = rect.top();
                if !top.is_finite() || rect.height() <= 0.0 {
                    continue;
                }
                let viewport = window
                    .inner_height()
                    .ok()
                    .and_then(|value| value.as_f64())
                    .unwrap_or(800.0);
                if top >= 8.0 && top + rect.height().min(120.0) <= viewport {
                    return;
                }
                let current = window.scroll_y().unwrap_or(0.0);
                let desired = (current + top - 76.0).max(0.0);
                window.scroll_to_with_x_and_y(0.0, desired);
                return;
            }
        });
    }

    fn load_thread_slice(
        &self,
        target: ThreadTarget,
        cursor: Option<String>,
        done: Callback<Result<ThreadSlice, String>>,
    ) {
        spawn_local(async move {
            let result =
                crate::state::bridge::dynamic::thread_slice(&target, cursor.as_deref()).await;
            done.try_run(result);
        });
    }

    fn load_public_thread(
        &self,
        host: String,
        id: String,
        status: Callback<Result<Status, String>>,
        context: Callback<Result<Context, String>>,
    ) {
        let for_status = (host.clone(), id.clone());
        spawn_local(async move {
            let result = crate::public::status(&for_status.0, &for_status.1)
                .await
                .map_err(|failure| failure.message());
            if let Ok(found) = &result {
                cache_public_status(&for_status.0, found);
            }
            status.try_run(result);
        });
        spawn_local(async move {
            let target = ThreadTarget::Public {
                host: host.clone(),
                id: id.clone(),
            };
            let result = crate::state::bridge::dynamic::thread_slice(&target, None)
                .await
                .map(|slice| {
                    for s in slice.ancestors.iter().chain(slice.descendants.iter()) {
                        cache_public_status(&host, s);
                    }
                    Context {
                        ancestors: slice.ancestors,
                        descendants: slice.descendants,
                    }
                });
            context.try_run(result);
        });
    }

    fn public_account(&self, host: &str, id: &str) -> Option<Account> {
        lookup_public_account(host, id, |entry| entry.account.clone())
            .or_else(|| find_public_account_by_handle(host, id))
            .or_else(|| {
                let local_host = self.session().map(|s| s.host);
                with_sdk(|sdk| sdk.read_account_by_handle(host, id, local_host.as_deref()))
            })
    }

    fn load_public_account(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Account, String>>,
    ) {
        spawn_local(async move {
            let result = crate::public::account(&host, &id)
                .await
                .map_err(|failure| failure.message());
            if let Ok(account) = &result {
                cache_public_account(&host, account);
                PUBLIC_ACCOUNT.with(|cache| {
                    let mut map = cache.borrow_mut();
                    let keys = public_account_alias_keys(&map, &host, &id);
                    for key in keys {
                        map.entry(key).or_default().account = Some(account.clone());
                    }
                });
                revision().update(|n| *n += 1);
            }
            // The screen may be left while the read is in flight; its callback and
            // signals are disposed with it, and `run` panics on a disposed value.
            done.try_run(result);
        });
    }

    fn public_account_statuses(&self, host: &str, id: &str) -> Vec<Status> {
        lookup_public_account(host, id, |entry| entry.statuses.clone()).unwrap_or_default()
    }

    fn public_account_statuses_loaded(&self, host: &str, id: &str) -> bool {
        lookup_public_account(host, id, |entry| entry.statuses.is_some().then_some(())).is_some()
    }

    fn public_account_meta(&self, host: &str, id: &str) -> Option<PageMeta> {
        lookup_public_account(host, id, |entry| entry.meta.clone())
    }

    fn public_account_pinned_statuses(&self, host: &str, id: &str) -> Vec<Status> {
        lookup_public_account(host, id, |entry| entry.pinned.clone()).unwrap_or_default()
    }

    fn public_account_pinned_statuses_loaded(&self, host: &str, id: &str) -> bool {
        lookup_public_account(host, id, |entry| entry.pinned.is_some().then_some(())).is_some()
    }

    fn load_public_account_pinned_statuses(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Status>, String>>,
    ) {
        spawn_local(async move {
            let result = crate::public::account_statuses_page_query(
                &host,
                &id,
                &ProfilePostQuery::pinned(),
                None,
            )
            .await
            .map_err(|failure| failure.message());
            if let Ok((statuses, _)) = &result {
                for s in statuses {
                    cache_public_status(&host, s);
                }
                PUBLIC_ACCOUNT.with(|cache| {
                    let mut held_accounts = cache.borrow_mut();
                    let keys = public_account_alias_keys(&held_accounts, &host, &id);
                    for key in keys {
                        held_accounts.entry(key).or_default().pinned = Some(statuses.clone());
                    }
                });
                revision().update(|n| *n += 1);
            }
            let result = result.map(|(statuses, _)| statuses);
            done.try_run(result);
        });
    }

    fn load_public_account_statuses(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Status>, String>>,
    ) {
        spawn_local(async move {
            let result = crate::public::account_statuses_page(&host, &id, None)
                .await
                .map_err(|failure| failure.message());
            if let Ok((statuses, meta)) = &result {
                for s in statuses {
                    cache_public_status(&host, s);
                }
                if store_public_account_statuses(&host, &id, statuses, meta, true) {
                    revision().update(|n| *n += 1);
                }
            }
            let result = result.map(|(statuses, _)| statuses);
            done.try_run(result);
        });
    }

    fn server_profile_queries(&self) -> Signal<bool> {
        let protocol = crate::state::bridge::provider::protocol();
        Signal::derive(move || protocol.get().supports_server_profile_queries())
    }

    fn load_public_account_statuses_query(
        &self,
        host: String,
        id: String,
        query: ProfilePostQuery,
        after: Option<String>,
        done: Callback<Result<(Vec<Status>, PageMeta), String>>,
    ) {
        spawn_local(async move {
            let result =
                crate::public::account_statuses_page_query(&host, &id, &query, after.as_deref())
                    .await
                    .map(|(statuses, meta)| {
                        for s in &statuses {
                            cache_public_status(&host, s);
                        }
                        (statuses, meta)
                    })
                    .map_err(|failure| failure.message());
            done.try_run(result);
        });
    }

    fn load_public_account_follow_query(
        &self,
        host: String,
        id: String,
        followers: bool,
        query: FollowListQuery,
        after: Option<String>,
        done: Callback<Result<(Vec<Account>, Option<String>), String>>,
    ) {
        spawn_local(async move {
            let result = crate::public::account_follow_page_query(
                &host,
                &id,
                followers,
                &query,
                after.as_deref(),
            )
            .await
            .map(|(accounts, meta)| {
                for acct in &accounts {
                    cache_public_account(&host, acct);
                }
                (accounts, meta.next)
            })
            .map_err(|failure| failure.message());
            done.try_run(result);
        });
    }

    fn load_public_account_statuses_before(
        &self,
        host: String,
        id: String,
        max_id: String,
        done: Callback<Result<(Vec<Status>, PageMeta), String>>,
    ) {
        spawn_local(async move {
            let result = crate::public::account_statuses_page(&host, &id, Some(&max_id))
                .await
                .map_err(|failure| failure.message());
            if let Ok((older, meta)) = &result {
                for s in older {
                    cache_public_status(&host, s);
                }
                if store_public_account_statuses(&host, &id, older, meta, false) {
                    revision().update(|n| *n += 1);
                }
            }
            done.try_run(result);
        });
    }

    fn public_account_followers(&self, host: &str, id: &str) -> Option<Vec<Account>> {
        lookup_public_edges(host, id, true, |items, _| Some(items.clone()))
    }

    fn public_account_followers_cursor(&self, host: &str, id: &str) -> Option<String> {
        lookup_public_edges(host, id, true, |_, cursor| cursor.clone())
    }

    fn load_public_account_followers(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Account>, String>>,
    ) {
        self.load_public_account_followers_page(
            host,
            id,
            None,
            None,
            Callback::new(move |res: Result<(Vec<Account>, Option<String>), String>| {
                done.try_run(res.map(|(items, _)| items));
            }),
        );
    }

    fn load_public_account_followers_page(
        &self,
        host: String,
        id: String,
        after: Option<String>,
        q: Option<String>,
        done: Callback<Result<(Vec<Account>, Option<String>), String>>,
    ) {
        load_public_edge_page(host, id, true, after, q, done);
    }

    fn public_account_following(&self, host: &str, id: &str) -> Option<Vec<Account>> {
        lookup_public_edges(host, id, false, |items, _| Some(items.clone()))
    }

    fn public_account_following_cursor(&self, host: &str, id: &str) -> Option<String> {
        lookup_public_edges(host, id, false, |_, cursor| cursor.clone())
    }

    fn load_public_account_following(
        &self,
        host: String,
        id: String,
        done: Callback<Result<Vec<Account>, String>>,
    ) {
        self.load_public_account_following_page(
            host,
            id,
            None,
            None,
            Callback::new(move |res: Result<(Vec<Account>, Option<String>), String>| {
                done.try_run(res.map(|(items, _)| items));
            }),
        );
    }

    fn load_public_account_following_page(
        &self,
        host: String,
        id: String,
        after: Option<String>,
        q: Option<String>,
        done: Callback<Result<(Vec<Account>, Option<String>), String>>,
    ) {
        load_public_edge_page(host, id, false, after, q, done);
    }

    fn load_relationships(
        &self,
        ids: Vec<String>,
        done: Callback<Result<Vec<Relationship>, String>>,
    ) {
        if ids.is_empty() || crate::state::bridge::session_token().is_none() {
            done.try_run(Ok(Vec::new()));
            return;
        }
        spawn_local(async move {
            let mut out = Vec::new();
            let Some(transport) = crate::state::bridge::instance_transport() else {
                done.try_run(Ok(Vec::new()));
                return;
            };
            for chunk in ids.chunks(40) {
                let mut path = String::from("/api/v1/accounts/relationships?");
                for (i, id) in chunk.iter().enumerate() {
                    if i > 0 {
                        path.push('&');
                    }
                    path.push_str("id[]=");
                    path.push_str(id);
                }
                let Ok(url) = transport.url(&path) else {
                    continue;
                };
                if let Ok(rels) = transport
                    .fetch::<Vec<Relationship>>(transport.get(url))
                    .await
                {
                    out.extend(rels);
                }
            }
            done.try_run(Ok(out));
        });
    }

    fn load_profile(
        &self,
        id: String,
        account: Callback<Result<Account, String>>,
        relationship: Callback<Result<Option<Relationship>, String>>,
    ) {
        // The screen asks for both halves when either is missing, so a profile whose
        // island carried the account but no relationship would otherwise re-read the
        // account it is already painting. The paint is the answer for the account; only
        // the relationship is healed over the wire.
        let painted = crate::state::bridge::seed::painted_account(&id);
        let for_account = id.clone();
        let asked = crate::state::bridge::session_identity();
        spawn_local(async move {
            let found = match painted {
                Some(painted) => Ok(painted),
                None => {
                    let res = actions::account(&for_account).await;
                    if let Ok(acc) = &res {
                        if crate::state::bridge::still_signed_in_as(asked.as_ref()) {
                            dispatch(Command::AccountsUpserted {
                                accounts: vec![acc.clone()],
                            });
                        }
                    }
                    res
                }
            };
            account.try_run(found);
        });
        spawn_local(async move {
            relationship.try_run(actions::relationship(&id).await);
        });
    }

    fn reply_composer(&self, parent: String, replies: RwSignal<Vec<Status>>) -> Option<ChildrenFn> {
        Some(Arc::new(move || {
            view! {
                <crate::routes::status::reply::ReplyComposer
                    parent=parent.clone()
                    replies=replies
                />
            }
            .into_any()
        }))
    }

    fn public_host(&self) -> Option<String> {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("meta[name=nodus-instance-host]")
                    .ok()
                    .flatten()
            })
            .and_then(|meta| meta.get_attribute("content"))
            .filter(|host| !host.trim().is_empty())
    }

    fn session(&self) -> Option<SessionView> {
        with_sdk(|sdk| {
            sdk.state().session.get().map(|session| SessionView {
                host: session.host,
                account_id: session.account_id,
                acct: session.acct,
            })
        })
    }

    fn follow_requests(&self) -> Option<Vec<Account>> {
        None
    }

    fn load_follow_requests(&self, done: Callback<Result<Vec<Account>, String>>) {
        spawn_local(async move {
            done.try_run(actions::follow_requests().await);
        });
    }

    fn lists(&self) -> Option<Vec<nodus_client_core::model::List>> {
        crate::state::bridge::seed::lists()
    }

    fn load_lists(&self, done: Callback<Result<Vec<nodus_client_core::model::List>, String>>) {
        spawn_local(async move {
            done.try_run(actions::lists().await);
        });
    }

    fn search_accounts(&self, query: String, done: Callback<Result<Vec<Account>, String>>) {
        // Who asked. The search goes out on the transport of the account signed in now, while
        // the store write below lands in whichever SDK is installed when the answer arrives;
        // a switch in between would leave one account's ids under the other's host.
        let asked = crate::state::bridge::session_identity();
        spawn_local(async move {
            let result = crate::state::bridge::actions::search(&query, true)
                .await
                .map(|found| found.accounts);
            // A handle profile route (`/@name@server`, rewritten to `{host}/{name}`) is
            // resolved from this store by the frame's gutter
            // banner read, so the account screen's lookup must not be the only place that
            // knows the id.
            if let Ok(accounts) = &result {
                if crate::state::bridge::still_signed_in_as(asked.as_ref()) {
                    dispatch(Command::AccountsUpserted {
                        accounts: accounts.clone(),
                    });
                }
            }
            done.try_run(result);
        });
    }

    fn load_list_accounts(&self, id: String, done: Callback<Result<Vec<Account>, String>>) {
        spawn_local(async move {
            done.try_run(actions::list_accounts(&id).await);
        });
    }

    fn action(&self, action: Action, done: Callback<Result<ActionResult, String>>) {
        spawn_local(async move {
            let result = match action {
                Action::Favourite { id, on } => {
                    actions::favourite(&id, on).await.map(ActionResult::Status)
                }
                Action::Reblog { id, on } => {
                    actions::reblog(&id, on).await.map(ActionResult::Status)
                }
                Action::Bookmark { id, on } => {
                    actions::bookmark(&id, on).await.map(ActionResult::Status)
                }
                Action::DeleteStatus(id) => actions::delete_status(&id)
                    .await
                    .map(|()| ActionResult::None),
                Action::Vote { poll, choices } => {
                    actions::vote(&poll, &choices).await.map(ActionResult::Poll)
                }
                Action::Reply { parent, text } => {
                    actions::publish(&actions::NewStatus::reply(text, &parent))
                        .await
                        .map(ActionResult::Status)
                }
                Action::Follow { id, on } => actions::follow(&id, on)
                    .await
                    .map(ActionResult::Relationship),
                Action::Mute { id, on } => {
                    actions::mute(&id, on).await.map(ActionResult::Relationship)
                }
                Action::Block { id, on } => {
                    let asked = crate::state::bridge::session_identity();
                    let result = actions::block(&id, on)
                        .await
                        .map(ActionResult::Relationship);
                    if crate::state::bridge::still_signed_in_as(asked.as_ref()) {
                        if should_prune_block(on, &result) {
                            dispatch(Command::AccountStatusesRemoved {
                                account_id: id.clone(),
                            });
                            timeline::cache_home();
                        } else if should_restore_block(on, &result) {
                            dispatch(Command::AccountStatusesRestored {
                                account_id: id.clone(),
                            });
                        }
                    }
                    result
                }
                Action::AnswerFollowRequest { id, accept } => {
                    if accept {
                        actions::authorize_follow_request(&id)
                            .await
                            .map(ActionResult::Relationship)
                    } else {
                        actions::reject_follow_request(&id)
                            .await
                            .map(|()| ActionResult::None)
                    }
                }
                Action::ReadConversation(id) => actions::mark_conversation_read(&id)
                    .await
                    .map(|()| ActionResult::None),
                Action::MuteConversation { id, on } => actions::mute_conversation(&id, on)
                    .await
                    .map(ActionResult::Conversation),
                Action::CreateList(title) => {
                    actions::create_list(&title).await.map(ActionResult::List)
                }
                Action::RenameList { id, title } => actions::rename_list(&id, &title)
                    .await
                    .map(ActionResult::List),
                Action::DeleteList(id) => {
                    actions::delete_list(&id).await.map(|()| ActionResult::None)
                }
                Action::SetListMember {
                    list,
                    account,
                    member,
                } => actions::set_list_member(&list, &account, member)
                    .await
                    .map(|()| ActionResult::None),
                Action::DeleteFilter(id) => actions::delete_filter(&id)
                    .await
                    .map(|()| ActionResult::None),
                Action::FeatureTag(name) => actions::feature_tag(&name)
                    .await
                    .map(|()| ActionResult::None),
                Action::UnfeatureTag(id) => actions::unfeature_tag(&id)
                    .await
                    .map(|()| ActionResult::None),
                Action::CancelScheduled(id) => actions::cancel_scheduled(&id)
                    .await
                    .map(|()| ActionResult::None),
                Action::OpenMedia { urls, index } => {
                    if let Some(url) = urls.get(index) {
                        crate::media::expand_one(url.clone(), String::new());
                    }
                    Ok(ActionResult::None)
                }
                Action::UpdateProfile { display_name, note } => {
                    actions::update_profile(display_name, note)
                        .await
                        .map(ActionResult::Account)
                }
            };
            if let Ok(ActionResult::Status(status)) = &result {
                dispatch(Command::StatusesUpserted {
                    statuses: vec![status.clone()],
                });
            }
            done.try_run(result);
        });
    }

    fn body(&self, route: &Route) -> Option<ChildrenFn> {
        match route {
            Route::Compose => Some(Arc::new(|| {
                view! { <crate::routes::compose::Compose/> }.into_any()
            })),
            Route::ComposeEdit(id) => {
                let id = id.clone();
                Some(Arc::new(move || {
                    view! { <crate::routes::compose::ComposeEdit id=id.clone()/> }.into_any()
                }))
            }
            #[cfg(feature = "admin")]
            Route::Admin(section) => {
                let section = section.clone();
                Some(Arc::new(move || {
                    view! { <crate::routes::admin::Admin section=section.clone()/> }.into_any()
                }))
            }
            #[cfg(feature = "admin")]
            Route::Moderation(section) => {
                let section = section.clone();
                Some(Arc::new(move || {
                    view! { <crate::routes::moderation::Moderation section=section.clone()/> }
                        .into_any()
                }))
            }
            _ => None,
        }
    }

    fn settings_body(&self, section: SettingsSection) -> Option<ChildrenFn> {
        Some(Arc::new(move || {
            view! { <crate::routes::settings::SettingsBody section/> }.into_any()
        }))
    }

    fn session_host(&self) -> Option<String> {
        crate::state::bridge::session_host()
    }

    fn now_millis(&self) -> f64 {
        js_sys::Date::now()
    }

    fn query(&self, key: &str) -> Option<String> {
        crate::router::query_param(key)
    }

    fn drop_account(&self, kind: &nodus_client_sdk::page::PageKind, account: &str) {
        dispatch(Command::PageAccountDropped {
            kind: kind.clone(),
            account: account.to_owned(),
        });
    }

    fn last_path(&self) -> Option<String> {
        LAST_PATH.with(|last| {
            let path = last.borrow();
            (!path.is_empty()).then(|| path.clone())
        })
    }

    fn status(&self, id: &str) -> Option<Status> {
        crate::state::bridge::seed::painted_status(id)
            .or_else(|| with_sdk(|sdk| sdk.read_status(id)))
            .or_else(|| find_public_status(id))
    }

    fn public_status(&self, _host: &str, id: &str) -> Option<Status> {
        find_public_status(id)
            .or_else(|| crate::state::bridge::seed::painted_status(id))
            .or_else(|| with_sdk(|sdk| sdk.read_status(id)))
    }

    fn context(&self, id: &str) -> Option<Context> {
        crate::state::bridge::seed::thread_context(id)
    }

    fn account(&self, id: &str) -> Option<Account> {
        crate::state::bridge::seed::painted_account(id)
            .or_else(|| with_sdk(|sdk| sdk.read_account(id)))
    }

    fn account_by_handle(&self, host: &str, name: &str) -> Option<Account> {
        let local_host = self.session().map(|s| s.host);
        crate::state::bridge::seed::painted_account_by_handle(host, name, local_host.as_deref())
            .or_else(|| {
                with_sdk(|sdk| sdk.read_account_by_handle(host, name, local_host.as_deref()))
            })
            .or_else(|| find_public_account_by_handle(host, name))
    }

    fn relationship(&self, id: &str) -> Option<Relationship> {
        crate::state::bridge::seed::painted_relationship(id)
    }

    fn profile_banners(&self) -> Option<nodus_pages::profile::ProfileBanners> {
        Some(crate::state::bridge::profile_banners::reader())
    }

    fn navigate(&self, path: String) {
        crate::router::navigate_href(&path);
    }

    fn infinite_more(&self, active: Signal<bool>, on_load: Callback<()>) -> Option<ChildrenFn> {
        Some(std::sync::Arc::new(move || {
            view! { <crate::ui::infinite::Infinite active=active on_load=on_load/> }.into_any()
        }))
    }

    fn after(&self, delay_ms: u32, f: Callback<()>) {
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(delay_ms).await;
            let _ = f.try_run(());
        });
    }
}

fn public_edges_entry_matches(
    key: &(String, String, bool),
    host: &str,
    id: &str,
    resolved_id: Option<&str>,
    followers: bool,
) -> bool {
    if key.2 != followers || !key.0.trim().eq_ignore_ascii_case(host.trim()) {
        return false;
    }
    let wanted = normalized_account_segment(id);
    if wanted.is_empty() {
        return false;
    }
    let held = normalized_account_segment(&key.1);
    held == wanted
        || resolved_id.is_some_and(|resolved| held == normalized_account_segment(resolved))
}

fn lookup_public_edges<T>(
    host: &str,
    id: &str,
    followers: bool,
    pick: impl Fn(&Vec<Account>, &Option<String>) -> Option<T>,
) -> Option<T> {
    let resolved = public_account_id_for(host, id);
    PUBLIC_EDGES.with(|cache| {
        let map = cache.borrow();
        if let Some((items, cursor)) = map.get(&(host.to_owned(), id.to_owned(), followers))
            && let Some(value) = pick(items, cursor)
        {
            return Some(value);
        }
        map.iter().find_map(|(key, (items, cursor))| {
            public_edges_entry_matches(key, host, id, resolved.as_deref(), followers)
                .then(|| pick(items, cursor))
                .flatten()
        })
    })
}

#[expect(
    clippy::type_complexity,
    reason = "internal helper carries the paged (items, next_cursor) Callback signature"
)]
fn load_public_edge_page(
    host: String,
    id: String,
    followers: bool,
    after: Option<String>,
    q: Option<String>,
    done: Callback<Result<(Vec<Account>, Option<String>), String>>,
) {
    let is_append = after.is_some();
    let has_query = q.as_deref().is_some_and(|s| !s.trim().is_empty());
    spawn_local(async move {
        let result = if followers {
            crate::public::account_followers_page(&host, &id, after.as_deref(), q.as_deref()).await
        } else {
            crate::public::account_following_page(&host, &id, after.as_deref(), q.as_deref()).await
        }
        .map(|(accounts, meta)| (accounts, meta.next))
        .map_err(|failure| failure.message());
        if let Ok((ref accounts, ref next)) = result {
            for acct in accounts {
                cache_public_account(&host, acct);
            }
            if !has_query {
                let resolved = public_account_id_for(&host, &id);
                PUBLIC_EDGES.with(|cache| {
                    let mut map = cache.borrow_mut();
                    let mut keys: Vec<(String, String, bool)> = map
                        .keys()
                        .filter(|key| {
                            public_edges_entry_matches(
                                key,
                                &host,
                                &id,
                                resolved.as_deref(),
                                followers,
                            )
                        })
                        .cloned()
                        .collect();
                    let primary = (host.clone(), id.clone(), followers);
                    if !keys.contains(&primary) {
                        keys.push(primary);
                    }
                    if let Some(resolved_id) = resolved.as_ref() {
                        let resolved_key = (host.clone(), resolved_id.clone(), followers);
                        if !keys.contains(&resolved_key) {
                            keys.push(resolved_key);
                        }
                    }
                    let previous = keys.iter().find_map(|key| map.get(key).cloned());
                    let (items, cursor) = if is_append {
                        let (mut items, _) = previous.unwrap_or_default();
                        for acct in accounts {
                            if !items.iter().any(|existing| existing.id == acct.id) {
                                items.push(acct.clone());
                            }
                        }
                        (items, next.clone())
                    } else {
                        (accounts.clone(), next.clone())
                    };
                    for key in keys {
                        map.insert(key, (items.clone(), cursor.clone()));
                    }
                });
                revision().update(|n| *n += 1);
            }
        }
        done.try_run(result);
    });
}

/// A successful block is the only block response that may prune the blocked account's
/// statuses locally; a failed block leaves state untouched.
fn should_prune_block(on: bool, result: &Result<ActionResult, String>) -> bool {
    on && result.is_ok()
}

/// A successful unblock lifts the session's local suppression of that account.
fn should_restore_block(on: bool, result: &Result<ActionResult, String>) -> bool {
    !on && result.is_ok()
}

fn which(kind: &TimelineKind) -> (Timeline, Option<String>) {
    match kind {
        TimelineKind::Home => (Timeline::Home, None),
        TimelineKind::Local => (Timeline::Local, None),
        TimelineKind::Federated => (Timeline::Federated, None),
        TimelineKind::Account(id) => (Timeline::Account(id.clone()), None),
        TimelineKind::List(id) => (Timeline::List(id.clone()), None),
        // The tag travels beside the timeline, not inside it: the SDK keys the store by
        // "tag" and reads the requested name from the request.
        TimelineKind::Tag(name) => (Timeline::Tag, Some(name.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A painted profile is the runtime's answer even though no SDK is installed:
    /// `with_sdk` panics in that state, so falling through to it would fail the test.
    #[test]
    fn a_painted_account_answers_before_the_sdk() {
        crate::state::bridge::seed::paint_for_test(
            r#"{"kind":"account","account":{"id":"01PAINTED","acct":"ada"}}"#,
        );
        let account = <ClientRuntime as Runtime>::account(&ClientRuntime, "01PAINTED")
            .expect("the painted account answers");
        assert_eq!(account.id, "01PAINTED");
    }

    #[test]
    fn only_a_successful_block_prunes_the_blocked_account() {
        let ok = Ok(ActionResult::None);
        assert!(should_prune_block(true, &ok));
        assert!(!should_prune_block(false, &ok));
        assert!(!should_prune_block(true, &Err("refused".to_owned())));
        assert!(should_restore_block(false, &ok));
        assert!(!should_restore_block(true, &ok));
        assert!(!should_restore_block(false, &Err("refused".to_owned())));
    }

    fn parsed_account(id: &str, acct: &str) -> Account {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "acct": acct,
        }))
        .expect("test account decodes")
    }

    fn parsed_status(id: &str, account: &Account) -> Status {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "created_at": "2026-01-01T00:00:00Z",
            "content": "<p>hello</p>",
            "visibility": "public",
            "account": account,
        }))
        .expect("test status decodes")
    }

    #[test]
    fn uppercase_route_handle_resolves_seeded_public_account_aliases() {
        let host = "alias-case.test";
        let account = parsed_account("01maj", "Colon_BR@alias-case.test");
        let status = parsed_status("90", &account);
        seed_public_account(
            host,
            "01maj",
            account.clone(),
            Some(vec![status.clone()]),
            Some(vec![status]),
        );
        seed_public_account_meta(
            host,
            "01maj",
            &account,
            PageMeta {
                next: Some("80".to_owned()),
                backfill_pending: true,
            },
        );

        let runtime = ClientRuntime;
        let found = <ClientRuntime as Runtime>::public_account(&runtime, host, "Colon_BR")
            .expect("mixed-case handle finds seeded account");
        assert_eq!(found.id, "01maj");

        let statuses =
            <ClientRuntime as Runtime>::public_account_statuses(&runtime, host, "Colon_BR");
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].id, "90");
        assert!(<ClientRuntime as Runtime>::public_account_statuses_loaded(
            &runtime, host, "COLON_BR"
        ));
        let meta = <ClientRuntime as Runtime>::public_account_meta(&runtime, host, "Colon_BR")
            .expect("mixed-case handle finds seeded meta");
        assert_eq!(meta.next.as_deref(), Some("80"));
        assert!(meta.backfill_pending);
        assert_eq!(
            <ClientRuntime as Runtime>::public_account_pinned_statuses(&runtime, host, "Colon_BR")
                .len(),
            1
        );
        assert!(
            <ClientRuntime as Runtime>::public_account_pinned_statuses_loaded(
                &runtime, host, "Colon_BR"
            )
        );
    }

    #[test]
    fn storing_a_statuses_page_updates_meta_and_cursors_across_all_aliases() {
        let host = "cursor-case.test";
        let account = parsed_account("7", "Colon_BR@cursor-case.test");
        let first = parsed_status("90", &account);
        let second = parsed_status("80", &account);
        seed_public_account(host, "7", account.clone(), Some(vec![first.clone()]), None);
        seed_public_account_meta(
            host,
            "7",
            &account,
            PageMeta {
                next: Some("80".to_owned()),
                backfill_pending: false,
            },
        );

        let changed = store_public_account_statuses(
            host,
            "7",
            &[second.clone()],
            &PageMeta {
                next: Some("70".to_owned()),
                backfill_pending: true,
            },
            false,
        );
        assert!(changed);
        let runtime = ClientRuntime;
        let statuses =
            <ClientRuntime as Runtime>::public_account_statuses(&runtime, host, "COLON_BR");
        assert_eq!(statuses.len(), 2);
        assert!(statuses.iter().any(|status| status.id == "90"));
        assert!(statuses.iter().any(|status| status.id == "80"));
        let meta = <ClientRuntime as Runtime>::public_account_meta(&runtime, host, "Colon_BR")
            .expect("alias keeps the updated meta");
        assert_eq!(meta.next.as_deref(), Some("70"));
        assert!(meta.backfill_pending);

        // An empty pending page keeps the asking cursor instead of ending pagination.
        let _ = store_public_account_statuses(
            host,
            "7",
            &[],
            &PageMeta {
                next: None,
                backfill_pending: true,
            },
            false,
        );
        let meta = <ClientRuntime as Runtime>::public_account_meta(&runtime, host, "Colon_BR")
            .expect("cursor survives a pending empty page");
        assert_eq!(meta.next.as_deref(), Some("70"));
    }

    #[test]
    fn public_status_lookup_matches_ids_ignoring_case() {
        let host = "status-case.test";
        let account = parsed_account("01maj", "Colon_BR@status-case.test");
        let status = parsed_status("01May", &account);
        seed_public_status(host, Some("01Map"), &status);
        assert_eq!(
            find_public_status("01may").map(|held| held.id),
            Some("01May".to_owned())
        );
        assert_eq!(
            find_public_status("01map").map(|held| held.id),
            Some("01May".to_owned())
        );
    }

    #[test]
    fn watching_a_sync_topic_returns_a_release_callback() {
        let release = <ClientRuntime as Runtime>::watch_topic(
            &ClientRuntime,
            "thread:01map",
            Callback::new(|()| ()),
        );
        let release = release.expect("the browser runtime subscribes to client-sync topics");
        release.run(());
    }

    #[test]
    fn a_thread_backfill_done_marks_every_tracked_target_not_pending() {
        let session = ThreadTarget::Session("01Map".to_owned());
        let public = ThreadTarget::Public {
            host: "Misskey.IO".to_owned(),
            id: "01map".to_owned(),
        };
        for target in [&session, &public] {
            crate::state::bridge::dynamic::remember_thread_meta(
                target,
                PageMeta {
                    next: Some("older".to_owned()),
                    backfill_pending: true,
                },
            );
        }

        assert!(crate::state::bridge::dynamic::mark_thread_backfill_done(
            "01MAP"
        ));
        for target in [&session, &public] {
            let meta = crate::state::bridge::dynamic::thread_meta(target);
            assert!(!meta.backfill_pending, "pending cleared for {target:?}");
            assert_eq!(meta.next.as_deref(), Some("older"));
        }
    }

    #[test]
    fn public_thread_meta_keys_ignore_host_and_id_case() {
        let target = ThreadTarget::Public {
            host: "Misskey.IO".to_owned(),
            id: "01Map".to_owned(),
        };
        crate::state::bridge::dynamic::remember_thread_meta(
            &target,
            PageMeta {
                next: Some("older".to_owned()),
                backfill_pending: false,
            },
        );
        let lookup = ThreadTarget::Public {
            host: "misskey.io".to_owned(),
            id: "01map".to_owned(),
        };
        assert_eq!(
            crate::state::bridge::dynamic::thread_meta(&lookup)
                .next
                .as_deref(),
            Some("older")
        );
    }
}
