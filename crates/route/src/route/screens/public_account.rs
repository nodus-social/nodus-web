//! An account a visitor reached from a shared post: its header, posts, and graph.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Status};

use crate::components::CardRenderer;
use crate::lists::account_row::AccountRow;
use crate::relative_age;

use super::super::{BACKFILL_POLL_MS, Runtime, live};
use super::account::profile_rows;
use super::profile_state::{failure as profile_failure, loading as profile_loading};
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
    // The address may name the account rather than number it. Once the first read comes
    // back the account's own id is known, and every further read uses that: a name is an
    // address, an id is what the graph endpoints take.
    let resolved = RwSignal::new(
        account
            .get_untracked()
            .map_or_else(|| id.clone(), |found| found.id),
    );
    let tab = RwSignal::new(Tab::Posts);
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
    graph::on_tab(
        runtime, tab, resolved, graph_host, followers, following, error, alive,
    );

    let age_of = Callback::new(move |created: String| {
        relative_age(&created, runtime.get_value().now_millis())
    });
    let statuses_view = Signal::derive(move || statuses.get());
    let fields = Signal::derive(move || {
        account
            .get()
            .map(|profile| profile_rows(&profile.fields))
            .unwrap_or_default()
    });
    let card = StoredValue::new(card);
    let age_of = StoredValue::new(age_of);
    let link_host = host.clone();
    let active = Signal::derive(move || tab.get().label().to_owned());
    let tabs: ChildrenFn = Arc::new(move || {
        view! {
            <crate::chrome::ButtonTabList
                labels=vec!["Posts".to_owned(), "Followers".to_owned(), "Following".to_owned()]
                active=active
                on_select=Callback::new(move |label: String| tab.set(Tab::of(&label)))
            />
        }
        .into_any()
    });
    let list_host = link_host;
    let rows: ChildrenFn = Arc::new(move || {
        let host = list_host.clone();
        let sentinel = auto_more.clone();
        view! {
            <div>
                {move || if tab.get() == Tab::Posts {
                    let sentinel = sentinel.clone();
                    view! {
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
                    // A row's account from this instance's own API carries a bare local
                    // `acct`; qualify it with the host the page was read from, so the
                    // handle link names that account and not one with the same name here.
                    let row_host = host.clone();
                    let all_rows = StoredValue::new(
                        shown
                            .into_iter()
                            .map(|mut found| {
                                let acct = found.acct.trim_start_matches('@').to_owned();
                                if !acct.contains('@') && !row_host.is_empty() {
                                    found.acct = format!("{acct}@{row_host}");
                                }
                                found
                            })
                            .collect::<Vec<_>>(),
                    );
                    let (filter, set_filter) = signal(String::new());
                    let (visible_limit, set_visible_limit) = signal(25usize);
                    let placeholder = if is_followers {
                        "Filter followers by name or @handle…"
                    } else {
                        "Filter following by name or @handle…"
                    };
                    let filtered = Memo::new(move |_| {
                        let q = filter.get().trim().to_ascii_lowercase();
                        all_rows.with_value(|rows| {
                            if q.is_empty() {
                                rows.clone()
                            } else {
                                rows.iter()
                                    .filter(|a| {
                                        a.acct.to_ascii_lowercase().contains(&q)
                                            || a.display_name.to_ascii_lowercase().contains(&q)
                                    })
                                    .cloned()
                                    .collect()
                            }
                        })
                    });
                    view! {
                        <div class="flex flex-col gap-3">
                            <div class="flex flex-wrap items-center gap-2">
                                <input
                                    type="search"
                                    class="input input-bordered input-sm flex-1 min-w-48"
                                    placeholder=placeholder
                                    aria-label=placeholder
                                    prop:value=move || filter.get()
                                    on:input=move |ev| {
                                        set_filter.set(event_target_value(&ev));
                                        set_visible_limit.set(25);
                                    }
                                />
                                <span class="text-xs opacity-60">
                                    {move || {
                                        let total = filtered.with(Vec::len);
                                        let shown_n = total.min(visible_limit.get());
                                        format!("Showing {shown_n} of {total}")
                                    }}
                                </span>
                            </div>
                            <ul class="flex flex-col gap-2">
                                {move || {
                                    let limit = visible_limit.get();
                                    filtered
                                        .get()
                                        .into_iter()
                                        .take(limit)
                                        .map(|found| {
                                            view! {
                                                <AccountRow
                                                    note=found.note.clone()
                                                    account=found
                                                    on_open=Callback::new(move |path: String| {
                                                        runtime.get_value().navigate(path);
                                                    })
                                                />
                                            }
                                        })
                                        .collect_view()
                                }}
                            </ul>
                            <Show when=move || (filtered.with(Vec::len) > visible_limit.get())>
                                <button
                                    type="button"
                                    class="btn btn-outline btn-sm self-center"
                                    on:click=move |_| set_visible_limit.update(|n| *n += 25)
                                >
                                    "Show more"
                                </button>
                            </Show>
                        </div>
                    }.into_any()
                }}
            </div>
        }
        .into_any()
    });

    let tabs = StoredValue::new(tabs);
    let rows = StoredValue::new(rows);

    view! {
        <Show
            when=move || {
                account_loaded.get()
                    && statuses_loaded.get()
                    && account.get().is_some()
                    && account_error.get().is_none()
                    && statuses_error.get().is_none()
            }
            fallback=move || {
                if let Some(message) = account_error
                    .get()
                    .or_else(|| statuses_error.get())
                    .or_else(|| error.get())
                {
                    return profile_failure(message, Some(retry));
                }
                profile_loading("Looking this account up…")
            }
        >
            {move || account.get().map(|profile| view! {
                <crate::profile::ProfilePage
                    account=profile
                    relationship=None
                    statuses=statuses_view
                    show_statuses=tab.get() == Tab::Posts
                    show_verbs=false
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
                />
            })}
        </Show>
    }
}
