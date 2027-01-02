//! An account a visitor reached from a shared post: its header, posts, and graph.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Status};

use crate::components::CardRenderer;
use crate::relative_age;

use super::super::{Runtime, live};
use super::account::profile_rows;
use super::profile_state::failure as profile_failure;
use super::scroll;
mod graph;
use super::profile_tabs::{ProfileTabs, Tab, shows_posts};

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
    let initial_account = runtime.get_value().public_account(&host, &id);
    let resolved_init = initial_account
        .as_ref()
        .map_or_else(|| id.clone(), |found| found.id.clone());
    let account = RwSignal::new(initial_account);
    let resolved = RwSignal::new(resolved_init.clone());
    let statuses = RwSignal::new(
        runtime
            .get_value()
            .public_account_statuses(&host, &resolved_init),
    );
    let pinned = RwSignal::new(
        runtime
            .get_value()
            .public_account_pinned_statuses(&host, &resolved_init),
    );
    let account_loaded = RwSignal::new(account.get_untracked().is_some());
    let statuses_loaded = RwSignal::new(
        runtime
            .get_value()
            .public_account_statuses_loaded(&host, &resolved_init),
    );
    let pinned_loaded = RwSignal::new(
        runtime
            .get_value()
            .public_account_pinned_statuses_loaded(&host, &resolved_init),
    );
    let account_error = RwSignal::new(None::<String>);
    let statuses_error = RwSignal::new(None::<String>);
    let followers = RwSignal::new(
        runtime
            .get_value()
            .public_account_followers(&host, &resolved_init),
    );
    let following = RwSignal::new(
        runtime
            .get_value()
            .public_account_following(&host, &resolved_init),
    );
    let followers_cursor = RwSignal::new(
        runtime
            .get_value()
            .public_account_followers_cursor(&host, &resolved_init),
    );
    let following_cursor = RwSignal::new(
        runtime
            .get_value()
            .public_account_following_cursor(&host, &resolved_init),
    );
    let followers_loading = RwSignal::new(false);
    let following_loading = RwSignal::new(false);
    let followers_query = RwSignal::new(super::follow_list::FollowListQuery::default());
    let following_query = RwSignal::new(super::follow_list::FollowListQuery::default());
    // The address may name the account rather than number it. Once the first read comes
    // back the account's own id is known, and every further read uses that: a name is an
    // address, an id is what the graph endpoints take.
    let tab = RwSignal::new(initial_tab);
    let post_filter = RwSignal::new(
        if initial_tab == nodus_web::shared::router::ProfileTab::Media {
            super::post_controls::PostFilter::MediaOnly
        } else {
            super::post_controls::PostFilter::All
        },
    );
    let post_sort = RwSignal::new(super::post_controls::PostSort::Newest);
    let post_query = Signal::derive(move || super::post_controls::ProfilePostQuery {
        filter: post_filter.get(),
        sort: post_sort.get(),
        pinned: false,
    });
    let initial_query = super::post_controls::ProfilePostQuery {
        filter: post_filter.get_untracked(),
        sort: post_sort.get_untracked(),
        pinned: false,
    };
    // A server-painted Media tab already fetched only_media statuses, and a cached
    // Posts page may hold media rows: seed the filtered view from them (filtered locally
    // when needed) so the first frame is not empty while the query page refreshes.
    let initial_filtered = if initial_query.is_default() {
        Vec::new()
    } else {
        initial_query.apply_local(statuses.get_untracked())
    };
    let initial_filtered_cursor = if initial_query.is_default() {
        None
    } else {
        runtime
            .get_value()
            .public_account_meta(&host, &resolved_init)
            .and_then(|meta| meta.next)
    };
    let filtered_statuses = RwSignal::new(initial_filtered);
    let filtered_cursor = RwSignal::new(initial_filtered_cursor);
    let filtered_query = RwSignal::new(initial_query);
    let filtered_loading = RwSignal::new(false);
    let filtered_seq = RwSignal::new(0_u64);
    let filtered_blocked = RwSignal::new(false);
    let older_blocked = RwSignal::new(false);
    let link_id = id.clone();
    let placeholder_id = id.clone();
    let placeholder_host = host.clone();
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();
    let meta_host = host.clone();
    let page_meta = Signal::derive(move || {
        runtime.get_value().revision().get();
        let resolved_id = resolved.get();
        runtime
            .get_value()
            .public_account_meta(&meta_host, &resolved_id)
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
    let older_pending = RwSignal::new(false);
    let poll_attempt = RwSignal::new(0_u32);
    let poll_stopped = RwSignal::new(false);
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
                            let has_rows = !found.is_empty();
                            statuses_error.set(None);
                            error.set(None);
                            statuses.update(|held| {
                                live::merge_newest_statuses(held, found);
                            });
                            // An empty older page while backfill is pending parks the
                            // infinite-scroll sentinel. Each pending poll has just pulled
                            // the freshly stored rows; let the sentinel continue deeper so
                            // a new profile fills its whole history without an F5.
                            if has_rows {
                                older_blocked.set(false);
                                filtered_blocked.set(false);
                            }
                        }
                        Err(message) => {
                            poll_stopped.set(true);
                            statuses_error.set(Some(message));
                        }
                    }
                });
            },
        );
        runtime
            .get_value()
            .load_public_account_statuses(statuses_host.clone(), wanted, done);
    });

    let pinned_host = host.clone();
    let pinned_pending = RwSignal::new(false);
    let load_pinned = Callback::new(move |()| {
        if pinned_loaded.get_untracked() || pinned_pending.get_untracked() {
            return;
        }
        pinned_pending.set(true);
        let wanted = resolved.get_untracked();
        let done = Callback::new(move |result: Result<Vec<Status>, String>| {
            alive.if_alive(|| {
                pinned_pending.set(false);
                pinned_loaded.set(true);
                match result {
                    Ok(found) => pinned.set(found),
                    Err(_) => pinned.set(Vec::new()),
                }
            });
        });
        runtime
            .get_value()
            .load_public_account_pinned_statuses(pinned_host.clone(), wanted, done);
    });

    Effect::new(move |_| {
        if !account_loaded.get_untracked() {
            load_account.run(());
        }
        if !statuses_loaded.get_untracked() {
            load_statuses.run(());
        }
        if matches!(tab.get(), Tab::Posts)
            && post_query.get().is_default()
            && !pinned_loaded.get_untracked()
        {
            load_pinned.run(());
        }
    });

    let refresh_host = host.clone();
    let refresh_statuses = Callback::new(move |()| {
        if !pending.get_untracked()
            || poll_stopped.get_untracked()
            || statuses_error.get_untracked().is_some()
        {
            return;
        }
        if statuses_pending.get_untracked() || older_pending.get_untracked() {
            poll_attempt.update(|attempt| *attempt = attempt.saturating_add(1));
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
                                live::merge_newest_statuses(held, found);
                            });
                        }
                        Err(message) => {
                            poll_stopped.set(true);
                            error.set(Some(message));
                        }
                    }
                    poll_attempt.update(|attempt| *attempt = attempt.saturating_add(1));
                });
            },
        );
        runtime
            .get_value()
            .load_public_account_statuses(refresh_host.clone(), wanted, done);
    });
    Effect::new(move |_| {
        if !pending.get()
            || poll_stopped.get()
            || !alive.is_alive()
            || statuses_error.get().is_some()
        {
            return;
        }
        let has_items = !statuses.with(Vec::is_empty);
        let attempt = poll_attempt.get();
        let Some(delay_ms) = live::next_backfill_poll_ms(attempt, has_items) else {
            return;
        };
        runtime.get_value().after(
            delay_ms,
            Callback::new(move |()| {
                alive.if_alive(|| {
                    if pending.get_untracked()
                        && !poll_stopped.get_untracked()
                        && statuses_error.get_untracked().is_none()
                    {
                        refresh_statuses.run(());
                    }
                });
            }),
        );
    });

    let f_host = host.clone();
    let load_filtered_statuses = Callback::new(
        move |(query, after, reset): (
            super::post_controls::ProfilePostQuery,
            Option<String>,
            bool,
        )| {
            if query.is_default() {
                return;
            }
            if !reset && filtered_loading.get_untracked() {
                return;
            }
            let seq = filtered_seq.get_untracked().wrapping_add(1);
            filtered_seq.set(seq);
            filtered_loading.set(true);
            error.set(None);
            let requested = after.clone();
            let done = Callback::new(
                move |result: Result<
                    (Vec<Status>, nodus_web::shared::pagination::PageMeta),
                    String,
                >| {
                    alive.if_alive(|| {
                        if filtered_seq.get_untracked() != seq {
                            return;
                        }
                        filtered_loading.set(false);
                        match result {
                            Ok((items, meta)) => {
                                let empty = items.is_empty();
                                let pending = meta.backfill_pending;
                                if reset {
                                    filtered_statuses.set(items);
                                } else {
                                    filtered_statuses.update(|held| {
                                        live::append_unique_statuses(held, items);
                                    });
                                }
                                let next = if reset {
                                    meta.next
                                } else {
                                    live::cursor_after_page(
                                        requested.clone(),
                                        meta.next,
                                        empty,
                                        pending,
                                    )
                                };
                                filtered_cursor.set(next);
                                filtered_blocked.set(empty && pending);
                                error.set(None);
                            }
                            Err(message) => {
                                // Keep the rows and cursor already held so a retry resumes
                                // instead of turning a transient error into the end of the list.
                                error.set(Some(message));
                            }
                        }
                    });
                },
            );
            runtime.get_value().load_public_account_statuses_query(
                f_host.clone(),
                resolved.get_untracked(),
                query,
                after,
                done,
            );
        },
    );

    Effect::new(move |_| {
        let query = post_query.get();
        if query.is_default() {
            filtered_loading.set(false);
            return;
        }
        if filtered_query.get_untracked() != query {
            filtered_query.set(query);
            filtered_statuses.set(Vec::new());
            filtered_cursor.set(None);
            filtered_blocked.set(false);
        }
        load_filtered_statuses.run((query, None, true));
    });

    // The Media tab and the Media only filter are two doors into the same query: using
    // either follows the other, so the tab strip and filter bar never disagree.
    Effect::new(move |_| {
        let filter = post_filter.get();
        let current = tab.get();
        if filter == super::post_controls::PostFilter::MediaOnly && current == Tab::Posts {
            tab.set(Tab::Media);
        } else if filter != super::post_controls::PostFilter::MediaOnly && current == Tab::Media {
            tab.set(Tab::Posts);
        }
    });

    // Only an authoritative page cursor arms the sentinel. A status id is not a paging
    // cursor: falling back to the last row would make auto-more fire immediately even when
    // the page reported no continuation.
    let older_cursor = Signal::derive(move || {
        if !post_query.get().is_default() {
            return filtered_cursor.get();
        }
        page_meta.get().and_then(|meta| meta.next)
    });
    let older_host = host.clone();
    let load_older = Callback::new(move |before: Option<String>| {
        if !alive.is_alive() {
            return;
        }
        let query = post_query.get_untracked();
        if !query.is_default() {
            if let Some(after) = before {
                load_filtered_statuses.run((query, Some(after), false));
            }
            return;
        }
        if older_pending.get_untracked() || statuses_pending.get_untracked() {
            return;
        }
        let Some(last) = before else {
            return;
        };
        older_pending.set(true);
        error.set(None);
        let done = Callback::new(
            move |result: Result<
                (Vec<Status>, nodus_web::shared::pagination::PageMeta),
                String,
            >| {
                alive.if_alive(|| {
                    older_pending.set(false);
                    match result {
                        Ok((older, meta)) => {
                            older_blocked.set(older.is_empty() && meta.backfill_pending);
                            statuses.update(|held| {
                                live::merge_newest_statuses(held, older);
                            });
                            error.set(None);
                        }
                        Err(message) => error.set(Some(message)),
                    }
                });
            },
        );
        runtime.get_value().load_public_account_statuses_before(
            older_host.clone(),
            resolved.get_untracked(),
            last,
            done,
        );
    });
    let next = scroll::cursor_cell(older_cursor);
    let auto_more = runtime.get_value().infinite_more(
        Signal::derive(move || {
            let blocked = if post_query.get().is_default() {
                older_blocked.get()
            } else {
                filtered_blocked.get()
            };
            shows_posts(tab.get())
                && (statuses_loaded.get() || !post_query.get().is_default())
                && older_cursor.get().is_some()
                && !older_pending.get()
                && !statuses_pending.get()
                && !filtered_loading.get()
                && !blocked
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
            poll_stopped.set(false);
            poll_attempt.set(0);
            load_statuses.run(());
        }
    });

    let graph_host = host.clone();
    let (more_followers, more_following, query_followers, query_following) = graph::on_tab(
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
        followers_query,
        following_query,
        error,
        alive,
    );

    let age_of = Callback::new(move |created: String| {
        relative_age(&created, runtime.get_value().now_millis())
    });
    let posts_view = Memo::new(move |_| {
        let query = post_query.get();
        let total = account.get().map(|a| a.statuses_count);
        if query.is_default() {
            super::post_controls::ProfilePostsView::project(
                statuses.get(),
                total,
                page_meta.get().and_then(|m| m.next),
                query,
                true,
            )
        } else {
            super::post_controls::ProfilePostsView::project(
                filtered_statuses.get(),
                total,
                filtered_cursor.get(),
                query,
                true,
            )
        }
    });
    let statuses_view = Signal::derive(move || posts_view.get().items);
    let pinned_statuses_view = Signal::derive(move || {
        if matches!(tab.get(), Tab::Posts) && post_query.get().is_default() {
            pinned.get()
        } else {
            Vec::new()
        }
    });
    let count_label = Signal::derive(move || {
        posts_view.with(super::post_controls::ProfilePostsView::count_label)
    });
    let fields = Signal::derive(move || {
        account
            .get()
            .map_or_default(|profile| profile_rows(&profile.fields))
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
    let select_tab = Callback::new(move |which: Tab| {
        if which == Tab::Media {
            post_filter.set(super::post_controls::PostFilter::MediaOnly);
        } else if which == Tab::Posts
            && post_filter.get_untracked() == super::post_controls::PostFilter::MediaOnly
        {
            post_filter.set(super::post_controls::PostFilter::All);
        }
        tab.set(which);
    });
    let filter_bar: ChildrenFn = Arc::new(move || {
        view! {
            <Show when=move || shows_posts(tab.get())>
                <div class="mt-2">
                    <super::post_controls::PostFilterBar
                        filter=post_filter
                        sort=post_sort
                        count_label=count_label
                    />
                </div>
            </Show>
        }
        .into_any()
    });
    let tabs: ChildrenFn = Arc::new(move || {
        view! {
            <ProfileTabs
                tab=Signal::derive(move || tab.get())
                base_href=base_href
                on_select=Some(select_tab)
                below=Some(filter_bar.clone())
            />
        }
        .into_any()
    });
    let list_host = host.clone();
    let rows: ChildrenFn = Arc::new(move || {
        let host = list_host.clone();
        let sentinel = auto_more.clone();
        view! {
            <div>
                {move || if shows_posts(tab.get()) {
                    let sentinel = sentinel.clone();
                    view! {
                        <Show when=move || {
                            posts_view.with(|v| v.items.is_empty())
                                && statuses_error.get().is_none()
                                && (!statuses_loaded.get()
                                    || filtered_loading.get()
                                    || (pending.get()
                                        && !poll_stopped.get()
                                        && poll_attempt.get() < live::MAX_BACKFILL_POLL_ATTEMPTS))
                        }>
                            <nodus_ui::StatusCardSkeletonList count=3/>
                        </Show>
                        <Show when=move || {
                            posts_view.with(|v| v.items.is_empty() && v.filtered)
                                && statuses_error.get().is_none()
                                && !filtered_loading.get()
                                && !pending.get()
                        }>
                            <p class="rounded-box border border-base-300 bg-base-100 p-4 text-sm opacity-70">
                                "No matching posts."
                            </p>
                        </Show>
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
                                older_pending.get()
                                    || statuses_pending.get()
                                    || filtered_loading.get()
                                    || older_cursor.get().is_none()
                            }
                            on:click=move |_| {
                                older_blocked.set(false);
                                filtered_blocked.set(false);
                                load_older.run(older_cursor.get_untracked());
                            }
                        >
                            "Load older posts"
                        </button>
                        {sentinel.clone().map(|more| more())}
                        <Show when=move || error.get().is_some()>
                            <div class="flex items-center gap-2">
                                <crate::Note class="text-error text-xs">
                                    {move || nodus_ui::capabilities::explain(error.get())}
                                </crate::Note>
                                <button
                                    class="btn btn-ghost btn-xs"
                                    on:click=move |_| {
                                        error.set(None);
                                        if post_query.get_untracked().is_default() {
                                            older_blocked.set(false);
                                            load_older.run(older_cursor.get_untracked());
                                        } else {
                                            filtered_blocked.set(false);
                                            let query = post_query.get_untracked();
                                            let reset = filtered_statuses.with_untracked(Vec::is_empty);
                                            let after = if reset {
                                                None
                                            } else {
                                                filtered_cursor.get_untracked()
                                            };
                                            load_filtered_statuses.run((query, after, reset));
                                        }
                                    }
                                >
                                    "Retry"
                                </button>
                            </div>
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
                    let active_query_is_default = if is_followers {
                        followers_query.with(super::follow_list::FollowListQuery::is_default)
                    } else {
                        following_query.with(super::follow_list::FollowListQuery::is_default)
                    };
                    let Some(shown) = list else {
                        return view! { <nodus_ui::AccountRowSkeletonList count=4/> }.into_any();
                    };
                    let is_loading_now = if is_followers {
                        followers_loading.get()
                    } else {
                        following_loading.get()
                    };
                    if shown.is_empty() && active_query_is_default && !is_loading_now {
                        let (expected, hidden_vis) = account.get().map_or((0, false), |a| {
                            let (count, vis) = if is_followers {
                                (a.followers_count, a.followers_visibility.as_deref())
                            } else {
                                (a.following_count, a.following_visibility.as_deref())
                            };
                            let hidden = matches!(vis, Some("private" | "followers"));
                            (count, hidden)
                        });
                        let empty = if hidden_vis {
                            if is_followers {
                                "This user hides their followers list.".to_owned()
                            } else {
                                "This user hides who they follow.".to_owned()
                            }
                        } else if expected > 0 {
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
                    let total_sig = Signal::derive(move || {
                        account.get().map(|a| {
                            if is_followers {
                                a.followers_count
                            } else {
                                a.following_count
                            }
                        })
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
                    let on_query_change = if is_followers { query_followers } else { query_following };
                    let graph_auto = runtime.get_value().infinite_more(
                        Signal::derive(move || has_more.get() && !is_loading.get()),
                        on_load_more,
                    );
                    view! {
                        <super::follow_list::RichFollowList
                            runtime=runtime.get_value()
                            rows=list_sig
                            peer_ids=peer_ids
                            placeholder=placeholder
                            has_more=has_more
                            loading=is_loading
                            total_count=total_sig
                            on_load_more=on_load_more
                            on_query_change=on_query_change
                            server_driven=true
                            auto_more=graph_auto.unwrap_or_else(|| Arc::new(|| ().into_any()))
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
    let show_statuses = Signal::derive(move || shows_posts(tab.get()));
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
                pinned_statuses=pinned_statuses_view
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
