//! The stateless runtime the server renders through.
//!
//! It answers only the reads the request already fetched. Everything else is reported as
//! unavailable, which the shared route renderer draws as that screen's own failure state.

use std::collections::HashMap;
use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Context, List, Relationship, Status};
use nodus_route::route::{Runtime, SessionView, TimelineKind, TimelineReply};
use nodus_state::page::{PageEntry, PageItems, PageKind};
use nodus_ui::session_style::SessionStyle;
use nodus_web::shared::pagination::PageMeta;

/// One prefetched timeline page.
#[derive(Default)]
pub struct StaticRuntime {
    statuses: Vec<Status>,
    cursor: Option<String>,
    pages: HashMap<PageKind, PageEntry>,
    query: HashMap<String, String>,
    statuses_by_id: HashMap<String, Status>,
    contexts: HashMap<String, Context>,
    accounts: HashMap<String, Account>,
    relationships: HashMap<String, Relationship>,
    profile_statuses: Option<(Vec<Status>, Option<String>)>,
    profile_meta: Option<PageMeta>,
    profile_pinned_statuses: Option<Vec<Status>>,
    lists: Option<Vec<List>>,
    session: Option<SessionView>,
    style: SessionStyle,
}

/// The session a screen reads, as the request's reader describes it.
///
/// One builder for every signed-in runtime so a screen that asks "who is signed in" gets
/// the session's own host and account id rather than a value guessed from the handle: a
/// Mastodon handle is bare (no `@host`), and a guessed host would lose the capability
/// answer and the bare-handle link rule.
fn session_of(reader: &crate::document::Reader) -> SessionView {
    SessionView {
        host: reader.host.clone(),
        account_id: reader.account_id.clone(),
        acct: reader.acct.clone(),
    }
}

impl StaticRuntime {
    /// A runtime with the signed-in reader, active session style, and no prefetched reads.
    #[must_use]
    pub fn signed_in_with_style(
        reader: &crate::document::Reader,
        style: SessionStyle,
    ) -> Arc<dyn Runtime> {
        Arc::new(Self {
            session: Some(session_of(reader)),
            style,
            ..Self::default()
        })
    }

    /// A runtime that can paint this page *as this reader*: the screens ask the runtime
    /// who is signed in, and the browser answers from its store. One page painted twice
    /// must not answer that question differently, so the server answers from the session.
    #[must_use]
    pub fn page_for(
        reader: &crate::document::Reader,
        statuses: Vec<Status>,
        cursor: Option<String>,
    ) -> Arc<dyn Runtime> {
        Arc::new(Self {
            statuses,
            cursor,
            session: Some(session_of(reader)),
            ..Self::default()
        })
    }

    /// A runtime that can paint the pages already fetched for this request as `reader`.
    ///
    /// The session is not optional here: the nested `RouteView` chooses the link rule from
    /// the runtime's session host, and a sessionless runtime drops the outer paint's
    /// session context, qualifying local handles that the reader's own host resolves.
    #[must_use]
    pub fn pages_for(
        reader: &crate::document::Reader,
        pages: impl IntoIterator<Item = (PageKind, PageEntry)>,
    ) -> Arc<dyn Runtime> {
        Arc::new(Self {
            pages: pages.into_iter().collect(),
            session: Some(session_of(reader)),
            ..Self::default()
        })
    }

    /// The same, with the request's query string available to routes that take one.
    #[must_use]
    pub fn pages_with_query_for(
        reader: &crate::document::Reader,
        pages: impl IntoIterator<Item = (PageKind, PageEntry)>,
        query: impl IntoIterator<Item = (String, String)>,
    ) -> Arc<dyn Runtime> {
        Arc::new(Self {
            pages: pages.into_iter().collect(),
            query: query.into_iter().collect(),
            session: Some(session_of(reader)),
            ..Self::default()
        })
    }

    /// One status and its conversation, without a session.
    ///
    /// This is the public/stateless paint: the screen must not draw a reply composer or a
    /// signed-in chrome on a shared link.
    #[must_use]
    pub fn thread(status: Status, context: Context) -> Arc<dyn Runtime> {
        let id = status.id.clone();
        Arc::new(Self {
            statuses_by_id: HashMap::from([(id.clone(), status)]),
            contexts: HashMap::from([(id, context)]),
            ..Self::default()
        })
    }

    /// One status and its conversation, painted as `reader`.
    ///
    /// The thread screen asks the runtime who is signed in: a signed-in paint draws the
    /// reply composer under the conversation, while the server keeps the plain reply card
    /// because it has no browser editor.
    #[must_use]
    pub fn thread_for(
        reader: &crate::document::Reader,
        status: Status,
        context: Context,
    ) -> Arc<dyn Runtime> {
        let id = status.id.clone();
        Arc::new(Self {
            statuses_by_id: HashMap::from([(id.clone(), status)]),
            contexts: HashMap::from([(id, context)]),
            session: Some(session_of(reader)),
            ..Self::default()
        })
    }

    /// One account, its relationship, and the posts already fetched for it, for a visitor.
    #[must_use]
    pub fn profile(
        account: Account,
        relationship: Option<Relationship>,
        statuses: Vec<Status>,
        cursor: Option<String>,
        pinned_statuses: Option<Vec<Status>>,
        backfill_pending: bool,
    ) -> Arc<dyn Runtime> {
        let profile_meta = Some(PageMeta {
            next: cursor.clone(),
            backfill_pending,
        });
        let mut pages = HashMap::new();
        if let Some(pinned) = pinned_statuses.as_ref() {
            pages.insert(
                PageKind::AccountStatuses(
                    account.id.clone(),
                    nodus_client_core::model::ProfilePostQuery::pinned(),
                ),
                PageEntry {
                    items: PageItems::Statuses(pinned.clone()),
                    cursor: None,
                    fetched_at: None,
                },
            );
        }
        Arc::new(Self {
            relationships: relationship
                .map(|relationship| (relationship.id.0.clone(), relationship))
                .into_iter()
                .collect(),
            accounts: HashMap::from([(account.id.clone(), account)]),
            pages,
            profile_statuses: Some((statuses, cursor)),
            profile_meta,
            profile_pinned_statuses: pinned_statuses,
            ..Self::default()
        })
    }

    /// The same profile painted as `reader`.
    ///
    /// The account screen reads the runtime's session to tell the reader's own profile —
    /// which offers no follow/mute/block verbs and one door into Settings — from somebody
    /// else's, exactly as the browser does from its own store.
    #[must_use]
    pub fn profile_for(
        reader: &crate::document::Reader,
        account: Account,
        relationship: Option<Relationship>,
        statuses: Vec<Status>,
        cursor: Option<String>,
        pinned_statuses: Option<Vec<Status>>,
        backfill_pending: bool,
    ) -> Arc<dyn Runtime> {
        let profile_meta = Some(PageMeta {
            next: cursor.clone(),
            backfill_pending,
        });
        let mut pages = HashMap::new();
        if let Some(pinned) = pinned_statuses.as_ref() {
            pages.insert(
                PageKind::AccountStatuses(
                    account.id.clone(),
                    nodus_client_core::model::ProfilePostQuery::pinned(),
                ),
                PageEntry {
                    items: PageItems::Statuses(pinned.clone()),
                    cursor: None,
                    fetched_at: None,
                },
            );
        }
        Arc::new(Self {
            relationships: relationship
                .map(|relationship| (relationship.id.0.clone(), relationship))
                .into_iter()
                .collect(),
            accounts: HashMap::from([(account.id.clone(), account)]),
            pages,
            profile_statuses: Some((statuses, cursor)),
            profile_meta,
            profile_pinned_statuses: pinned_statuses,
            session: Some(session_of(reader)),
            ..Self::default()
        })
    }

    /// The lists already fetched for this request, painted as `reader`.
    #[must_use]
    pub fn lists_for(reader: &crate::document::Reader, lists: Vec<List>) -> Arc<dyn Runtime> {
        Arc::new(Self {
            lists: Some(lists),
            session: Some(session_of(reader)),
            ..Self::default()
        })
    }
}

impl Runtime for StaticRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn timeline(&self, kind: &TimelineKind) -> TimelineReply {
        let (items, cursor) = match kind {
            TimelineKind::Account(_) | TimelineKind::List(_) => self
                .profile_statuses
                .clone()
                .unwrap_or((self.statuses.clone(), self.cursor.clone())),
            _ => (self.statuses.clone(), self.cursor.clone()),
        };
        TimelineReply {
            items,
            cursor,
            held: true,
            unavailable: false,
        }
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        done.run(Ok(()));
    }

    fn lists(&self) -> Option<Vec<List>> {
        self.lists.clone()
    }

    /// The client's infinite-scroll row, painted but inert.
    ///
    /// Hydration walks one tree: `None` here would leave the client's `<div>` with no
    /// counterpart in the server paint, and the walk would stop at the row. The server has
    /// no observer, so the row asks for nothing; the client attaches its observer to the
    /// same element after hydration.
    fn infinite_more(&self, _active: Signal<bool>, _on_load: Callback<()>) -> Option<ChildrenFn> {
        Some(std::sync::Arc::new(|| {
            view! { <div class="h-px w-full"></div> }.into_any()
        }))
    }

    fn session(&self) -> Option<SessionView> {
        self.session.clone()
    }

    fn public_host(&self) -> Option<String> {
        crate::document::instance_host()
    }

    fn session_host(&self) -> Option<String> {
        self.session.as_ref().map(|session| session.host.clone())
    }

    fn session_style(&self) -> SessionStyle {
        self.style.clone()
    }

    fn page(&self, kind: &PageKind) -> Option<PageEntry> {
        self.pages.get(kind).cloned()
    }

    fn load_page(
        &self,
        kind: PageKind,
        _cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        done.run(if self.pages.contains_key(&kind) {
            Ok(())
        } else {
            Err("This page is not available without the app.".to_owned())
        });
    }

    fn status(&self, id: &str) -> Option<Status> {
        self.statuses_by_id.get(id).cloned()
    }

    fn public_status(&self, _host: &str, id: &str) -> Option<Status> {
        self.status(id).or_else(|| {
            (self.statuses_by_id.len() == 1)
                .then(|| self.statuses_by_id.values().next().cloned())
                .flatten()
        })
    }

    fn context(&self, id: &str) -> Option<Context> {
        self.contexts.get(id).cloned().or_else(|| {
            (self.contexts.len() == 1)
                .then(|| self.contexts.values().next().cloned())
                .flatten()
        })
    }

    fn account(&self, id: &str) -> Option<Account> {
        self.accounts.get(id).cloned()
    }

    fn account_by_handle(&self, host: &str, name: &str) -> Option<Account> {
        let wanted_host = host.trim().to_ascii_lowercase();
        let wanted_name = name.trim().trim_start_matches('@').to_ascii_lowercase();
        let wanted_full = format!("{wanted_name}@{wanted_host}");
        let local_host = self.session.as_ref().map(|s| s.host.as_str());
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
        self.accounts
            .values()
            .find(|acct| {
                let norm = acct
                    .acct
                    .trim()
                    .trim_start_matches('@')
                    .to_ascii_lowercase();
                norm == wanted_full || (local_matches && !norm.contains('@') && norm == wanted_name)
            })
            .cloned()
    }

    fn relationship(&self, id: &str) -> Option<Relationship> {
        self.relationships.get(id).cloned()
    }

    fn load_thread(
        &self,
        id: String,
        status_done: Callback<Result<Status, String>>,
        context_done: Callback<Result<Context, String>>,
    ) {
        match (self.status(&id), self.context(&id)) {
            (Some(found_status), Some(found_context)) => {
                status_done.run(Ok(found_status));
                context_done.run(Ok(found_context));
            }
            _ => {
                let message = "This conversation is not available without the app.".to_owned();
                status_done.run(Err(message.clone()));
                context_done.run(Err(message));
            }
        }
    }

    fn public_account(&self, _host: &str, id: &str) -> Option<Account> {
        self.accounts.get(id).cloned().or_else(|| {
            (self.accounts.len() == 1)
                .then(|| self.accounts.values().next().cloned())
                .flatten()
        })
    }

    fn public_account_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        self.profile_statuses
            .as_ref()
            .map(|(statuses, _)| statuses.clone())
            .unwrap_or_default()
    }

    fn public_account_statuses_loaded(&self, _host: &str, _id: &str) -> bool {
        self.profile_statuses.is_some()
    }

    fn public_account_meta(&self, _host: &str, _id: &str) -> Option<PageMeta> {
        self.profile_meta.clone()
    }

    fn public_account_pinned_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        self.profile_pinned_statuses.clone().unwrap_or_default()
    }

    fn public_account_pinned_statuses_loaded(&self, _host: &str, _id: &str) -> bool {
        self.profile_pinned_statuses.is_some()
    }

    fn load_profile(
        &self,
        id: String,
        account: Callback<Result<Account, String>>,
        relationship: Callback<Result<Option<Relationship>, String>>,
    ) {
        match self.account(&id) {
            Some(found) => {
                account.run(Ok(found));
                relationship.run(Ok(self.relationship(&id)));
            }
            None => {
                let message = "This account is not available without the app.".to_owned();
                account.run(Err(message.clone()));
                relationship.run(Err(message));
            }
        }
    }

    fn now_millis(&self) -> f64 {
        crate::rows::now_millis()
    }

    fn query(&self, key: &str) -> Option<String> {
        self.query.get(key).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::StaticRuntime;
    use crate::document::Reader;

    /// Every page-bearing constructor carries the reader's session, so the nested
    /// `RouteView` keeps the session's link rule instead of falling back to an unsigned one.
    #[test]
    fn session_aware_page_constructors_keep_the_readers_host() {
        let reader = Reader {
            host: "parity-session-constructors.test".to_owned(),
            account_id: "1".to_owned(),
            acct: "ada".to_owned(),
            display_name: "Ada".to_owned(),
            avatar: String::new(),
        };
        let runtimes = [
            StaticRuntime::pages_for(&reader, Vec::new()),
            StaticRuntime::pages_with_query_for(
                &reader,
                Vec::new(),
                [("q".to_owned(), "rust".to_owned())],
            ),
            StaticRuntime::lists_for(&reader, Vec::new()),
        ];
        for runtime in runtimes {
            assert_eq!(
                runtime.session_host().as_deref(),
                Some(reader.host.as_str())
            );
            assert_eq!(
                runtime.session().map(|session| session.account_id),
                Some("1".to_owned())
            );
        }
    }
}
