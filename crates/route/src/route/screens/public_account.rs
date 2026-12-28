//! An account a visitor reached from a shared post: its header, posts, and graph.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Status};

use crate::components::CardRenderer;
use crate::relative_age;

use super::super::{BACKFILL_POLL_MS, Runtime, live};
use super::account::profile_rows;
use super::profile_state::failure as profile_failure;
use super::scroll;
mod graph;
mod tab;
use tab::Tab;

#[cfg(test)]
mod tests;

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "the header, tabs, posts and two graph lists share one screen"
)]
pub fn PublicAccountScreen(
    runtime: Arc<dyn Runtime>,
    host: String,
    id: String,
    card: CardRenderer,
    #[prop(optional)] initial_tab: nodus_web::shared::router::ProfileTab,
) -> impl IntoView {
    let runtime = StoredValue::new(runtime);
    let account = RwSignal::new(runtime.get_value().public_account(&host, &id));
    let statuses = RwSignal::new(runtime.get_value().public_account_statuses(&host, &id));
    let account_loaded = RwSignal::new(account.get_untracked().is_some());
    let statuses_loaded = RwSignal::new(
        runtime
            .get_value()
            .public_account_statuses_loaded(&host, &id),
    );
    let account_error = RwSignal::new(None::<String>);
    let statuses_error = RwSignal::new(None::<String>);
    let followers = RwSignal::new(runtime.get_value().public_account_followers(&host, &id));
    let following = RwSignal::new(runtime.get_value().public_account_following(&host, &id));
    let followers_cursor = RwSignal::new(
        runtime
            .get_value()
            .public_account_followers_cursor(&host, &id),
    );
    let following_cursor = RwSignal::new(
        runtime
            .get_value()
            .public_account_following_cursor(&host, &id),
    );
    let followers_loading = RwSignal::new(false);
    let following_loading = RwSignal::new(false);
    // The address may name the account rather than number it. Once the first read comes
    // back the account's own id is known, and every further read uses that: a name is an
    // address, an id is what the graph endpoints take.
    let resolved = RwSignal::new(
        account
            .get_untracked()
            .map_or_else(|| id.clone(), |found| found.id),
    );
    let tab = RwSignal::new(Tab::from_profile_tab(initial_tab));
    let post_filter = RwSignal::new(super::post_controls::PostFilter::All);
    let post_sort = RwSignal::new(super::post_controls::PostSort::Newest);
    let link_id = id.clone();
    let placeholder_id = id.clone();
    let placeholder_host = host.clone();
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();
    let meta_host = host.clone();
    let meta_id = id.clone();
    let page_meta = Signal::derive(move || {
        runtime.get_value().revision().get();
        runtime
            .get_value()
            .public_account_meta(&meta_host, &meta_id)
    });
    let pending = Signal::derive(move || page_meta.get().is_some_and(|meta| meta.backfill_pending));

    let load_host = host.clone();
    let load_id = id.clone();
    let account_pending = RwSignal::new(false);
    let load_account = Callback::new(move |()| {
        if account_loaded.get_untracked() || account_pending.get_untracked() {
            return;
        }
        account_pending.set(true);
        let browse_host = load_host.clone();
        let browse_id = load_id.clone();
        let done = Callback::new(move |result: Result<Account, String>| {
            alive.if_alive(|| {
                account_pending.set(false);
                account_loaded.set(true);
                match result {
                    Ok(found) => {
                        runtime.get_value().note_browse(
                            "profile",
                            browse_host.clone(),
                            browse_id.clone(),
                            Some(found.acct.clone()),
                            Some(format!(
                                "https://{}/@{}",
                                browse_host,
                                found.acct.split('@').next().unwrap_or(&found.acct)
                            )),
                        );
                        resolved.set(found.id.clone());
                        account.set(Some(found));
                        account_error.set(None);
                    }
                    Err(message) => account_error.set(Some(message)),
                }
            });
        });
        runtime
            .get_value()
            .load_public_account(load_host.clone(), load_id.clone(), done);
    });

    let statuses_host = host.clone();
    let statuses_pending = RwSignal::new(false);
    let load_statuses = Callback::new(move |()| {
        if statuses_loaded.get_untracked() || statuses_pending.get_untracked() {
            return;
        }
        statuses_pending.set(true);
        let wanted = resolved.get_untracked();
        let done = Callback::new(
            move |result: Result<Vec<nodus_client_core::model::Status>, String>| {
                alive.if_alive(|| {
                    statuses_pending.set(false);
                    statuses_loaded.set(true);
                    match result {
                        Ok(found) => {
                            statuses_error.set(None);
                            error.set(None);
                            statuses.update(|held| {
                                live::append_unique_statuses(held, found);
                            });
                        }
                        Err(message) => statuses_error.set(Some(message)),
                    }
                });
            },
        );
        runtime
            .get_value()
            .load_public_account_statuses(statuses_host.clone(), wanted, done);
    });

    Effect::new(move |_| {
        if !account_loaded.get_untracked() {
            load_account.run(());
        }
        if !statuses_loaded.get_untracked() {
            load_statuses.run(());
        }
    });

    let refresh_host = host.clone();
    let poll_tick = RwSignal::new(0_u32);
    let refresh_statuses = Callback::new(move |()| {
        if statuses_pending.get_untracked() {
            poll_tick.update(|tick| *tick = tick.wrapping_add(1));
            return;
        }
        statuses_pending.set(true);
        let wanted = resolved.get_untracked();
        let done = Callback::new(
            move |result: Result<Vec<nodus_client_core::model::Status>, String>| {
                alive.if_alive(|| {
                    statuses_pending.set(false);
                    match result {
                        Ok(found) => {
                            statuses_error.set(None);
                            error.set(None);
                            statuses.update(|held| {
                                live::append_unique_statuses(held, found);
                            });
                        }
                        Err(message) => error.set(Some(message)),
                    }
                    poll_tick.update(|tick| *tick = tick.wrapping_add(1));
                });
            },
        );
        runtime
            .get_value()
            .load_public_account_statuses(refresh_host.clone(), wanted, done);
    });
    Effect::new(move |_| {
        if !pending.get() || !alive.is_alive() || statuses_error.get().is_some() {
            return;
        }
        let _ = poll_tick.get();
        runtime.get_value().after(
            BACKFILL_POLL_MS,
            Callback::new(move |()| {
                alive.if_alive(|| refresh_statuses.run(()));
            }),
        );
    });

    // The Posts tab pages by the last status it holds: the sentinel asks for the older page
    // when it reaches the viewport, and the button stays for a paint with no observer.
    // Neither runs on the graph tabs, while a read is on its way, or after one failed.
    let older_cursor = Signal::derive(move || match page_meta.get() {
        Some(meta) => meta.next,
        None => statuses.with(|held| held.last().map(|status| status.id.clone())),
    });
    let older_host = host.clone();
    let older_id = id.clone();
    let older_pending = RwSignal::new(false);
    let load_older = Callback::new(move |before: Option<String>| {
        if !alive.is_alive() || older_pending.get_untracked() {
            return;
        }
        let Some(last) = before else {
            return;
        };
        older_pending.set(true);
        error.set(None);
        let done = Callback::new(move |result: Result<Vec<Status>, String>| {
            alive.if_alive(|| {
                older_pending.set(false);
                match result {
                    Ok(older) => {
                        // The list is keyed by status id, and a repeated key is a panic:
                        // an instance that shifted between the two reads must not hand
                        // the list an id it already holds.
                        statuses.update(|held| {
                            live::append_unique_statuses(held, older);
                        });
                    }
                    Err(message) => error.set(Some(message)),
                }
            });
        });
        runtime.get_value().load_public_account_statuses_before(
            older_host.clone(),
            older_id.clone(),
            last,
            done,
        );
    });
    let next = scroll::cursor_cell(older_cursor);
    let auto_more = runtime.get_value().infinite_more(
        Signal::derive(move || {
            tab.get() == Tab::Posts
                && statuses_loaded.get()
                && older_cursor.get().is_some()
                && !older_pending.get()
                && error.get().is_none()
        }),
        scroll::ask(alive, &next, load_older),
    );

    let retry = Callback::new(move |()| {
        if account_error.get_untracked().is_some() {
            account_error.set(None);
            account_loaded.set(false);
            load_account.run(());
        }
        if statuses_error.get_untracked().is_some() {
            statuses_error.set(None);
            statuses_loaded.set(false);
            load_statuses.run(());
        }
    });

    let graph_host = host.clone();
    let (more_followers, more_following) = graph::on_tab(
        runtime,
        tab,
        resolved,
        graph_host,
        followers,
        following,
        followers_cursor,
        following_cursor,
        followers_loading,
        following_loading,
        error,
        alive,
    );

    let age_of = Callback::new(move |created: String| {
        relative_age(&created, runtime.get_value().now_millis())
    });
    let statuses_total = Signal::derive(move || statuses.with(Vec::len));
    let statuses_view = Signal::derive(move || {
        super::post_controls::filter_and_sort(statuses.get(), post_filter.get(), post_sort.get())
    });
    let statuses_shown = Signal::derive(move || statuses_view.with(Vec::len));
    let fields = Signal::derive(move || {
        account
            .get()
            .map(|profile| profile_rows(&profile.fields))
            .unwrap_or_default()
    });
    let card = StoredValue::new(card);
    let age_of = StoredValue::new(age_of);
    let link_host = host.clone();
    let base_href = Signal::derive(move || {
        account.get().map_or_else(
            || format!("/@{link_id}@{link_host}"),
            |found| nodus_ui::links::account_path(&found.acct),
        )
    });
    let tabs: ChildrenFn = Arc::new(move || {
        view! {
            <nav
                class="tabs tabs-box flex flex-wrap gap-1 bg-base-200 p-1"
                role="tablist"
                aria-label="Profile sections"
            >
                {[Tab::Posts, Tab::Followers, Tab::Following].into_iter().map(|which| {
                    let href = move || format!("{}{}", base_href.get(), which.suffix());
                    let is_active = move || tab.get() == which;
                    view! {
                        <a
                            href=href
                            role="tab"
                            class="tab min-h-10 rounded-lg px-3 text-sm font-medium transition-colors"
                            class:tab-active=is_active
                            aria-selected=move || is_active().to_string()
                            on:click=move |ev| {
                                if ev.button() == 0
                                    && !ev.meta_key()
                                    && !ev.ctrl_key()
                                    && !ev.shift_key()
                                    && !ev.alt_key()
                                {
                                    tab.set(which);
                                }
                            }
                        >
                            {which.label()}
                        </a>
                    }
                }).collect_view()}
            </nav>
            <Show when=move || tab.get() == Tab::Posts>
                <div class="mt-2">
                    <super::post_controls::PostFilterBar
                        filter=post_filter
                        sort=post_sort
                        total=statuses_total
                        shown=statuses_shown
                    />
                </div>
            </Show>
        }
        .into_any()
    });
    let list_host = host.clone();
    let rows: ChildrenFn = Arc::new(move || {
        let host = list_host.clone();
        let sentinel = auto_more.clone();
        view! {
            <div>
                {move || if tab.get() == Tab::Posts {
                    let sentinel = sentinel.clone();
                    view! {
                        {move || statuses_error.get().map(|message| {
                            view! {
                                <div class="alert alert-soft alert-error mb-2 text-sm" role="alert">
                                    <span>{nodus_ui::capabilities::explain(Some(message))}</span>
                                    <button class="btn btn-sm" on:click=move |_| retry.run(())>"Retry"</button>
                                </div>
                            }
                        })}
                        <button
                            class="btn btn-ghost btn-sm w-full"
                            disabled=move || {
                                older_pending.get() || older_cursor.get().is_none()
                            }
                            on:click=move |_| load_older.run(older_cursor.get_untracked())
                        >
                            "Load older posts"
                        </button>
                        {sentinel.clone().map(|more| more())}
                        <Show when=move || pending.get()>
                            <p class="text-xs opacity-60">"Loading older posts…"</p>
                        </Show>
                        <Show when=move || error.get().is_some()>
                            <crate::Note class="text-error text-xs">
                                {move || nodus_ui::capabilities::explain(error.get())}
                            </crate::Note>
                        </Show>
                    }
                    .into_any()
                } else {
                    let is_followers = matches!(tab.get(), Tab::Followers);
                    let list = if is_followers {
                        followers.get()
                    } else {
                        following.get()
                    };
                    let Some(shown) = list else {
                        let msg = if is_followers {
                            "Loading followers…"
                        } else {
                            "Loading following…"
                        };
                        return view! {
                            <p class="flex items-center gap-2 text-sm opacity-70" role="status">
                                <span class="loading loading-spinner loading-xs"></span>
                                {msg}
                            </p>
                        }
                        .into_any();
                    };
                    if shown.is_empty() {
                        let expected = account.get().map_or(0, |a| {
                            if is_followers {
                                a.followers_count
                            } else {
                                a.following_count
                            }
                        });
                        let empty = if expected > 0 {
                            if is_followers {
                                format!(
                                    "This account has {expected} followers, but their server or privacy settings do not share the list."
                                )
                            } else {
                                format!(
                                    "This account follows {expected} accounts, but their server or privacy settings do not share the list."
                                )
                            }
                        } else if is_followers {
                            "No followers yet.".to_owned()
                        } else {
                            "Not following anyone yet.".to_owned()
                        };
                        return view! {
                            <p class="rounded-box border border-base-300 bg-base-100 p-4 text-sm opacity-75">
                                {empty}
                            </p>
                        }
                        .into_any();
                    }
                    let placeholder = if is_followers {
                        "Filter followers by name or @handle…"
                    } else {
                        "Filter following by name or @handle…"
                    };
                    let list_sig = Signal::derive(move || {
                        if is_followers {
                            followers.get().unwrap_or_default()
                        } else {
                            following.get().unwrap_or_default()
                        }
                    });
                    let peer_ids = Signal::derive(move || {
                        let other = if is_followers { following.get() } else { followers.get() };
                        other
                            .unwrap_or_default()
                            .into_iter()
                            .map(|a| a.id)
                            .collect::<std::collections::HashSet<_>>()
                    });
                    let has_more = Signal::derive(move || {
                        if is_followers {
                            followers_cursor.get().is_some()
                        } else {
                            following_cursor.get().is_some()
                        }
                    });
                    let is_loading = Signal::derive(move || {
                        if is_followers {
                            followers_loading.get()
                        } else {
                            following_loading.get()
                        }
                    });
                    let on_load_more = if is_followers { more_followers } else { more_following };
                    let s_host = host.clone();
                    let on_server_search = Callback::new(move |q: String| {
                        let q = q.trim().to_owned();
                        if q.len() < 2 {
                            return;
                        }
                        let done = Callback::new(
                            move |res: Result<(Vec<Account>, Option<String>), String>| {
                                alive.if_alive(|| {
                                    if let Ok((found, _)) = res {
                                        let target = if is_followers { followers } else { following };
                                        target.update(|slot| {
                                            let list = slot.get_or_insert_with(Vec::new);
                                            graph::merge_unique(list, found);
                                        });
                                    }
                                });
                            },
                        );
                        if is_followers {
                            runtime.get_value().load_public_account_followers_page(
                                s_host.clone(),
                                resolved.get_untracked(),
                                None,
                                Some(q),
                                done,
                            );
                        } else {
                            runtime.get_value().load_public_account_following_page(
                                s_host.clone(),
                                resolved.get_untracked(),
                                None,
                                Some(q),
                                done,
                            );
                        }
                    });
                    view! {
                        <super::follow_list::RichFollowList
                            runtime=runtime.get_value()
                            rows=list_sig
                            peer_ids=peer_ids
                            placeholder=placeholder
                            has_more=has_more
                            loading=is_loading
                            on_load_more=on_load_more
                            on_server_search=on_server_search
                            row_host=host.clone()
                        />
                    }.into_any()
                }}
            </div>
        }
        .into_any()
    });

    let tabs = StoredValue::new(tabs);
    let rows = StoredValue::new(rows);

    let show_failure =
        Memo::new(move |_| account_error.get().is_some() && account.with(Option::is_none));
    let profile_signal = Signal::derive(move || {
        account.get().unwrap_or_else(|| {
            super::profile_state::rough_account(
                placeholder_id.clone(),
                format!("{placeholder_id}@{placeholder_host}"),
                placeholder_id.clone(),
            )
        })
    });
    let show_statuses = Signal::derive(move || tab.get() == Tab::Posts);
    let loading_profile = Signal::derive(move || !account_loaded.get());

    view! {
        <Show
            when=move || !show_failure.get()
            fallback=move || {
                profile_failure(account_error.get().unwrap_or_default(), Some(retry))
            }
        >
            <crate::profile::ProfilePage
                account=profile_signal
                relationship=Signal::stored(None)
                statuses=statuses_view
                show_statuses=show_statuses
                show_verbs=Signal::stored(false)
                tabs=tabs.get_value()
                after=rows.get_value()
                card=card.get_value()
                age_of=age_of.get_value()
                fields=fields
                // A visitor's account was read from its own instance, so the id it
                // carries is that instance's numbering; asking the active instance's
                // style endpoint for it could draw a different local account's
                // banners. The server paints this page with no reader either, so the
                // visitor stays banner-free.
                banners=None
                owner=Signal::stored(false)
                loading=loading_profile
            />
        </Show>
    }
}
