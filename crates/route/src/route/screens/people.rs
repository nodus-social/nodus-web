//! One paged list of accounts.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, FollowListQuery};
use nodus_state::page::{PageEntry, PageItems, PageKind};

use crate::pages::people::{Kind, PeoplePage};

use super::super::{Action, ActionResult, Runtime};
use super::scroll;

/// The page key a list reads.
pub fn page(kind: Kind, id: &str) -> PageKind {
    match kind {
        Kind::Followers => PageKind::Followers(id.to_owned()),
        Kind::Following => PageKind::Following(id.to_owned()),
        Kind::Mutes => PageKind::Mutes,
        Kind::Blocks => PageKind::Blocks,
    }
}

fn accounts(entry: Option<PageEntry>) -> (Vec<Account>, Option<String>) {
    match entry {
        Some(PageEntry {
            items: PageItems::Accounts(items),
            cursor,
            ..
        }) => (items, cursor),
        _ => (Vec::new(), None),
    }
}

/// One of the four account lists, read through the SDK state machine.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one route screen loads and renders the paged account list"
)]
pub fn PeopleList(
    runtime: Arc<dyn Runtime>,
    #[prop(into)] id: String,
    kind: Kind,
    #[prop(optional)] total_count: Option<Signal<Option<u64>>>,
) -> impl IntoView {
    let runtime = StoredValue::new(runtime);
    let kind = StoredValue::new(kind);
    let id = StoredValue::new(id);
    let kind_val = kind.get_value();
    let is_graph = matches!(kind_val, Kind::Followers | Kind::Following);
    let is_followers = matches!(kind_val, Kind::Followers);
    let server_profile_queries = runtime.get_value().server_profile_queries();
    let server_driven = Signal::derive(move || is_graph && server_profile_queries.get());
    let query = RwSignal::new(FollowListQuery::default());

    let active_key = Signal::derive(move || {
        if server_driven.get() {
            PageKind::follow_list(id.get_value(), is_followers, &query.get())
        } else {
            page(kind.get_value(), &id.get_value())
        }
    });
    let (loading, set_loading) = signal(
        runtime
            .get_value()
            .page(&active_key.get_untracked())
            .is_none(),
    );
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();

    let snapshot = Memo::new(move |_| {
        runtime.get_value().revision().get();
        let key = active_key.get();
        accounts(runtime.get_value().page(&key))
    });
    let rows = Signal::derive(move || snapshot.get().0);
    let cursor = Signal::derive(move || snapshot.get().1);

    let load = Callback::new(move |(target_key, after): (PageKind, Option<String>)| {
        set_loading.set(true);
        error.set(None);
        let done = Callback::new(move |result: Result<(), String>| {
            alive.if_alive(|| {
                if let Err(message) = result {
                    error.set(Some(message));
                }
                set_loading.set(false);
            });
        });
        runtime.get_value().load_page(target_key, after, done);
    });

    // Fetch the first page (10 rows) whenever the query key changes and is not cached.
    Effect::new(move |_| {
        let key = active_key.get();
        let cached = runtime.get_value().page(&key);
        if cached.is_none() {
            load.run((key, None));
        } else {
            set_loading.set(false);
        }
    });

    // The sentinel may fire again before the loading flag settles; one read at a time.
    let auto_load = Callback::new(move |after: Option<String>| {
        if loading.get_untracked() {
            return;
        }
        load.run((active_key.get_untracked(), after));
    });
    let next = scroll::cursor_cell(cursor);
    let auto_more = runtime.get_value().infinite_more(
        Signal::derive(move || cursor.get().is_some() && !loading.get()),
        scroll::ask(alive, &next, auto_load),
    );

    let on_more = Callback::new(move |after: String| {
        load.run((active_key.get_untracked(), Some(after)));
    });
    let on_open = Callback::new(move |path: String| {
        runtime.get_value().navigate(path);
    });
    let on_undo = Callback::new(move |account: String| {
        let action = match kind.get_value() {
            Kind::Mutes => Action::Mute {
                id: account.clone(),
                on: false,
            },
            Kind::Blocks => Action::Block {
                id: account.clone(),
                on: false,
            },
            Kind::Followers | Kind::Following => return,
        };
        let key = active_key.get_untracked();
        let for_done = runtime.get_value();
        let done = Callback::new(move |result: Result<ActionResult, String>| match result {
            Ok(_) => for_done.drop_account(&key, &account),
            Err(message) => error.set(Some(message)),
        });
        runtime.get_value().action(action, done);
    });

    if is_graph {
        let placeholder = match kind_val {
            Kind::Followers => "Filter followers by name or @handle…",
            _ => "Filter following by name or @handle…",
        };
        let has_more = Signal::derive(move || cursor.get().is_some());
        let is_loading = Signal::derive(move || loading.get());
        let on_load_more = Callback::new(move |()| {
            if let Some(after) = cursor.get_untracked() {
                load.run((active_key.get_untracked(), Some(after)));
            }
        });
        let on_query_change = Callback::new(move |next_query: FollowListQuery| {
            query.set(next_query);
        });
        return view! {
            <div class="flex flex-col gap-2">
                <Show when=move || error.get().is_some()>
                    <crate::Note class="text-error text-xs">
                        {move || nodus_ui::capabilities::explain(error.get())}
                    </crate::Note>
                </Show>
                <super::follow_list::RichFollowList
                    runtime=runtime.get_value()
                    rows=rows
                    placeholder=placeholder
                    has_more=has_more
                    loading=is_loading
                    total_count=total_count.unwrap_or_else(|| Signal::stored(None))
                    on_load_more=on_load_more
                    on_query_change=on_query_change
                    server_driven=server_driven.get_untracked()
                    auto_more=auto_more.unwrap_or_else(|| Arc::new(|| ().into_any()))
                />
            </div>
        }
        .into_any();
    }

    view! {
        <PeoplePage
            kind=kind_val
            accounts=rows
            loading=Signal::derive(move || loading.get())
            error=error.into()
            cursor=cursor
            on_open=on_open
            on_undo=on_undo
            on_more=on_more
            auto_more=auto_more
        />
    }
    .into_any()
}

#[cfg(test)]
mod tests;
