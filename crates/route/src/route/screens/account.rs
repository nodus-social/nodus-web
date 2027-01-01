//! One account: who they are, whether we follow them, and what they posted.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Relationship};

use crate::chrome::LoadMore;
use crate::components::CardRenderer;
use crate::pages::people::Kind;

use super::super::{Action, Runtime, TimelineKind, live};
use super::people::PeopleList;
use super::profile_state::failure as profile_failure;
use super::scroll;
mod support;

use super::profile_tabs::{ProfileTabs, Tab, shows_posts};
pub(super) use support::profile_rows;
use support::toggle;

/// A profile page.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "a route screen owns its layout and its reads"
)]
pub fn AccountScreen(
    runtime: Arc<dyn Runtime>,
    id: String,
    card: CardRenderer,
    #[prop(optional)] initial_tab: nodus_web::shared::router::ProfileTab,
) -> impl IntoView {
    let runtime = StoredValue::new(runtime);
    let card = StoredValue::new(card);
    let account = RwSignal::new(runtime.get_value().account(&id));
    let relationship = RwSignal::new(runtime.get_value().relationship(&id));
    let relationship_failed = RwSignal::new(false);
    let account_loaded = RwSignal::new(account.get_untracked().is_some());
    let account_error = RwSignal::new(None::<String>);
    let profile_requested = RwSignal::new(false);
    let tab = RwSignal::new(initial_tab);
    let post_filter = RwSignal::new(
        if initial_tab == nodus_web::shared::router::ProfileTab::Media {
            super::post_controls::PostFilter::MediaOnly
        } else {
            super::post_controls::PostFilter::All
        },
    );
    let post_sort = RwSignal::new(super::post_controls::PostSort::Newest);
    let server_queries = runtime.get_value().server_profile_queries();
    let post_query = Signal::derive(move || super::post_controls::ProfilePostQuery {
        filter: post_filter.get(),
        sort: post_sort.get(),
        pinned: false,
    });
    let (loading, set_loading) = signal(false);
    let (filtered_loading, set_filtered_loading) = signal(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();

    let kind = StoredValue::new(TimelineKind::Account(id.clone()));
    let page_id_key = StoredValue::new(id.clone());
    let snapshot = Memo::new(move |_| {
        runtime.get_value().revision().get();
        runtime.get_value().timeline(&kind.get_value())
    });
    let statuses = Memo::new(move |_| snapshot.get().items);
    let pinned_page = Memo::new(move |_| {
        runtime.get_value().revision().get();
        let key = nodus_state::page::PageKind::AccountStatuses(
            page_id_key.get_value(),
            super::post_controls::ProfilePostQuery::pinned(),
        );
        runtime.get_value().page(&key)
    });
    let pinned_statuses = Memo::new(move |_| match pinned_page.get() {
        Some(nodus_state::page::PageEntry {
            items: nodus_state::page::PageItems::Statuses(items),
            ..
        }) => items,
        _ => Vec::new(),
    });
    let pinned_owner_key = Memo::new(move |_| {
        runtime.get_value().revision().get();
        let viewer = runtime
            .get_value()
            .session()
            .map_or_else(String::new, |session| {
                format!("{}::{}", session.host, session.account_id)
            });
        format!("{viewer}::{}", page_id_key.get_value())
    });
    let pinned_requested_for = RwSignal::new(None::<String>);
    let filtered_page = Memo::new(move |_| {
        let query = post_query.get();
        if query.is_default() || !server_queries.get() {
            return None;
        }
        runtime.get_value().revision().get();
        let key = nodus_state::page::PageKind::AccountStatuses(page_id_key.get_value(), query);
        runtime.get_value().page(&key)
    });
    let posts_view = Memo::new(move |_| {
        let query = post_query.get();
        let total = account.get().map(|a| a.statuses_count);
        if !query.is_default() && server_queries.get() {
            match filtered_page.get() {
                Some(nodus_state::page::PageEntry {
                    items: nodus_state::page::PageItems::Statuses(items),
                    cursor,
                    ..
                }) => super::post_controls::ProfilePostsView::project(
                    items, total, cursor, query, true,
                ),
                // While a server-backed filtered page is in flight, keep the SSR media
                // snapshot for the default Media-only paint. Non-newest orders wait for
                // the server rather than locally re-sorting/mixing an unscored snapshot.
                _ if query.sort == super::post_controls::PostSort::Newest => {
                    super::post_controls::ProfilePostsView::project(
                        statuses.get(),
                        total,
                        None,
                        query,
                        false,
                    )
                }
                _ => super::post_controls::ProfilePostsView::project(
                    Vec::new(),
                    total,
                    None,
                    query,
                    true,
                ),
            }
        } else {
            super::post_controls::ProfilePostsView::project(
                statuses.get(),
                total,
                snapshot.get().cursor,
                query,
                false,
            )
        }
    });
    let statuses_filtered = Signal::derive(move || posts_view.get().items);
    let pinned_statuses_view = Signal::derive(move || {
        if matches!(tab.get(), Tab::Posts) && post_query.get().is_default() {
            pinned_statuses.get()
        } else {
            Vec::new()
        }
    });
    let count_label = Signal::derive(move || {
        posts_view.with(super::post_controls::ProfilePostsView::count_label)
    });
    let cursor = Memo::new(move |_| posts_view.with(|v| v.next_cursor.clone()));
    let pending = Memo::new(move |_| {
        runtime.get_value().revision().get();
        runtime.get_value().timeline_pending(&kind.get_value())
    });
    let initial_posts = snapshot.get_untracked();
    let posts_loaded = RwSignal::new(initial_posts.held || initial_posts.unavailable);
    let posts_error = RwSignal::new(
        initial_posts
            .unavailable
            .then(|| "This profile's posts are not available without the app.".to_owned()),
    );
    let posts_retryable = !initial_posts.unavailable;
    let posts_pending = RwSignal::new(false);

    let load_pinned = Callback::new(move |()| {
        let owner = pinned_owner_key.get_untracked();
        if pinned_requested_for.get_untracked().as_deref() == Some(owner.as_str()) {
            return;
        }
        pinned_requested_for.set(Some(owner));
        let key = nodus_state::page::PageKind::AccountStatuses(
            page_id_key.get_value(),
            super::post_controls::ProfilePostQuery::pinned(),
        );
        let done = Callback::new(move |_result: Result<(), String>| {});
        runtime.get_value().load_page(key, None, done);
    });

    // Pinned posts live in their own page key and are loaded only when the Posts tab is
    // on show with default filters and no seeded page already answers for the active viewer.
    Effect::new(move |_| {
        let owner = pinned_owner_key.get();
        if !matches!(tab.get(), Tab::Posts) || !post_query.get().is_default() {
            return;
        }
        if pinned_page.get().is_some()
            || pinned_requested_for.get_untracked().as_deref() == Some(owner.as_str())
        {
            return;
        }
        load_pinned.run(());
    });

    let load_filtered = Callback::new(
        move |(query, after): (super::post_controls::ProfilePostQuery, Option<String>)| {
            if !server_queries.get_untracked() || query.is_default() {
                return;
            }
            let key = nodus_state::page::PageKind::AccountStatuses(page_id_key.get_value(), query);
            set_filtered_loading.set(true);
            error.set(None);
            let done = Callback::new(move |result: Result<(), String>| {
                alive.if_alive(|| {
                    if let Err(message) = result {
                        error.set(Some(message));
                    }
                    set_filtered_loading.set(false);
                });
            });
            runtime.get_value().load_page(key, after, done);
        },
    );

    // Fetch page 1 of a filtered/sorted Posts query when not cached in the SDK store.
    Effect::new(move |_| {
        let query = post_query.get();
        if query.is_default() || !server_queries.get() {
            set_filtered_loading.set(false);
            return;
        }
        let key = nodus_state::page::PageKind::AccountStatuses(page_id_key.get_value(), query);
        if runtime.get_value().page(&key).is_none() {
            load_filtered.run((query, None));
        } else {
            set_filtered_loading.set(false);
        }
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

    let poll_attempt = RwSignal::new(0_u32);
    let poll_stopped = RwSignal::new(false);
    let load_posts = Callback::new(move |after: Option<String>| {
        if posts_pending.get_untracked() {
            return;
        }
        posts_pending.set(true);
        set_loading.set(true);
        // A retry clears the refusal a failed page left, so the trigger may ask again.
        error.set(None);
        let first_page = after.is_none();
        let done = Callback::new(move |result: Result<(), String>| {
            alive.if_alive(|| {
                posts_pending.set(false);
                match result {
                    Ok(()) => {
                        if first_page {
                            posts_loaded.set(true);
                            posts_error.set(None);
                        }
                    }
                    Err(message) => {
                        if first_page {
                            posts_loaded.set(true);
                            posts_error.set(Some(message));
                            poll_stopped.set(true);
                        } else {
                            error.set(Some(message));
                        }
                    }
                }
                set_loading.set(false);
            });
        });
        runtime
            .get_value()
            .load_timeline(kind.get_value(), after, done);
    });

    let topic_refresh_queued = RwSignal::new(false);
    let refresh_posts_slot: StoredValue<Option<Callback<bool>>> = StoredValue::new(None);
    let refresh_posts = Callback::new(move |force: bool| {
        if !force && (!pending.get_untracked() || poll_stopped.get_untracked()) {
            return;
        }
        if posts_pending.get_untracked() {
            if force {
                topic_refresh_queued.set(true);
            }
            poll_attempt.update(|attempt| *attempt = attempt.saturating_add(1));
            return;
        }
        posts_pending.set(true);
        let done = Callback::new(move |result: Result<(), String>| {
            alive.if_alive(|| {
                posts_pending.set(false);
                match result {
                    Ok(()) => error.set(None),
                    Err(message) => {
                        poll_stopped.set(true);
                        error.set(Some(message));
                    }
                }
                poll_attempt.update(|attempt| *attempt = attempt.saturating_add(1));
                if topic_refresh_queued.get_untracked() {
                    topic_refresh_queued.set(false);
                    if let Some(again) = refresh_posts_slot.get_value() {
                        again.run(true);
                    }
                }
            });
        });
        if force {
            runtime
                .get_value()
                .refresh_timeline(&kind.get_value(), done);
        } else {
            runtime
                .get_value()
                .load_timeline(kind.get_value(), None, done);
        }
    });
    refresh_posts_slot.set_value(Some(refresh_posts));

    Effect::new(move |_| {
        if !pending.get() || poll_stopped.get() || !alive.is_alive() {
            return;
        }
        let attempt = poll_attempt.get();
        let Some(delay_ms) = live::next_backfill_poll_ms(attempt, false) else {
            return;
        };
        runtime.get_value().after(
            delay_ms,
            Callback::new(move |()| {
                alive.if_alive(|| {
                    if pending.get_untracked() && !poll_stopped.get_untracked() {
                        refresh_posts.run(false);
                    }
                });
            }),
        );
    });

    let stop_topic = runtime.get_value().watch_topic(
        &format!("account:{id}"),
        Callback::new(move |()| {
            alive.if_alive(|| {
                poll_stopped.set(false);
                poll_attempt.set(0);
                refresh_posts.run(true);
            });
        }),
    );
    if let Some(stop) = stop_topic {
        on_cleanup(move || stop.run(()));
    }

    let watched_id = id.clone();
    let stop_watch = runtime.get_value().watch_status_updates(Callback::new(
        move |incoming: nodus_client_core::model::Status| {
            alive.if_alive(|| {
                if !live::authored_by(&incoming, &watched_id) {
                    return;
                }
                // A live upsert can be an edit or a backfilled historical row. Only a
                // genuinely newer post may join the head of the account timeline; older
                // rows stay in the entity store/page reads and never move the cursor.
                let head = runtime
                    .get_value()
                    .timeline(&kind.get_value())
                    .items
                    .first()
                    .map(|head| (head.created_at.clone(), head.id.clone()));
                let Some((created_at, head_id)) = head else {
                    return;
                };
                let newer = (incoming.created_at.as_str(), incoming.id.as_str())
                    > (created_at.as_str(), head_id.as_str());
                if newer {
                    runtime
                        .get_value()
                        .append_timeline_status(&kind.get_value(), incoming);
                }
            });
        },
    ));
    if let Some(stop) = stop_watch {
        on_cleanup(move || stop.run(()));
    }

    let load_id = id.clone();
    let start_profile = Callback::new(move |()| {
        if profile_requested.get_untracked() {
            return;
        }
        if account_loaded.get_untracked() && relationship.get_untracked().is_some() {
            return;
        }
        profile_requested.set(true);
        let account_done = Callback::new(move |result: Result<Account, String>| {
            alive.if_alive(|| {
                account_loaded.set(true);
                match result {
                    Ok(found) => {
                        account_error.set(None);
                        account.set(Some(found));
                    }
                    Err(message) => {
                        if account.get_untracked().is_none() {
                            account_error.set(Some(message));
                        }
                    }
                }
            });
        });
        let relationship_done =
            Callback::new(move |result: Result<Option<Relationship>, String>| {
                alive.if_alive(|| match result {
                    Ok(found) => {
                        relationship_failed.set(false);
                        relationship.set(found);
                    }
                    // A profile whose relationship could not be read has no verbs worth
                    // drawing: three dead buttons read as "this account cannot be acted
                    // on", which is a claim, and the wrong one. The reason is shown
                    // instead, and the header keeps only what is true.
                    Err(message) => {
                        relationship_failed.set(true);
                        error.set(Some(message));
                    }
                });
            });
        runtime
            .get_value()
            .load_profile(load_id.clone(), account_done, relationship_done);
    });

    Effect::new(move |_| {
        if !account_loaded.get_untracked() || relationship.get_untracked().is_none() {
            start_profile.run(());
        }
        let held = snapshot.get_untracked();
        // A Media tab seeded from its filtered page already has its posts; loading the
        // unfiltered default timeline underneath it would throw that seed away.
        let seeded_filter =
            !post_query.get_untracked().is_default() && server_queries.get_untracked();
        if !held.held && !held.unavailable && !seeded_filter && !posts_loaded.get_untracked() {
            load_posts.run(None);
        }
    });

    let retry_profile = Callback::new(move |()| {
        account_error.set(None);
        account_loaded.set(false);
        profile_requested.set(false);
        start_profile.run(());
    });
    let retry_posts = Callback::new(move |()| {
        posts_error.set(None);
        posts_loaded.set(false);
        poll_stopped.set(false);
        poll_attempt.set(0);
        load_posts.run(None);
    });

    let load_active_posts = Callback::new(move |after: Option<String>| {
        let query = post_query.get_untracked();
        if !query.is_default() && server_queries.get_untracked() {
            load_filtered.run((query, after));
        } else {
            load_posts.run(after);
        }
    });

    // The timelines' scroll trigger: it asks for the next page at the viewport while the
    // Posts tab holds a cursor and no read is in flight or failed. The button stays below.
    let next = scroll::cursor_cell(cursor.into());
    let auto_more = runtime.get_value().infinite_more(
        Signal::derive(move || {
            shows_posts(tab.get())
                && (posts_loaded.get() || (!post_query.get().is_default() && server_queries.get()))
                && cursor.get().is_some()
                && !loading.get()
                && !filtered_loading.get()
                && !posts_pending.get()
                && error.get().is_none()
                && posts_error.get().is_none()
        }),
        scroll::ask(alive, &next, load_active_posts),
    );

    let page_id_for_tabs = StoredValue::new(id.clone());
    let base_href = Signal::derive(move || {
        account.get().map_or_else(
            || format!("/accounts/{}", page_id_for_tabs.get_value()),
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

    let followers_total = Signal::derive(move || account.get().map(|a| a.followers_count));
    let following_total = Signal::derive(move || account.get().map(|a| a.following_count));
    let page_id = StoredValue::new(id);
    let after: ChildrenFn = Arc::new(move || {
        view! {
            <Show when=move || shows_posts(tab.get())>
                <Show when=move || {
                    posts_view.with(|v| v.items.is_empty())
                        && posts_error.get().is_none()
                        && (!posts_loaded.get()
                            || loading.get()
                            || filtered_loading.get()
                            || (pending.get()
                                && !poll_stopped.get()
                                && poll_attempt.get() < live::MAX_BACKFILL_POLL_ATTEMPTS))
                }>
                    <nodus_ui::StatusCardSkeletonList count=3/>
                </Show>
                <Show when=move || {
                    posts_view.with(|v| v.items.is_empty() && v.filtered)
                        && posts_error.get().is_none()
                        && !loading.get()
                        && !filtered_loading.get()
                        && !pending.get()
                }>
                    <p class="rounded-box border border-base-300 bg-base-100 p-4 text-sm opacity-70">
                        "No matching posts."
                    </p>
                </Show>
                {move || posts_error.get().map(|message| {
                    view! {
                        <div class="alert alert-soft alert-error text-sm" role="alert">
                            <span>{nodus_ui::capabilities::explain(Some(message))}</span>
                            {posts_retryable.then(|| view! {
                                <button class="btn btn-sm" on:click=move |_| retry_posts.run(())>"Retry"</button>
                            })}
                        </div>
                    }
                })}
                <Show when=move || cursor.get().is_some()>
                    <LoadMore
                        loading=Signal::derive(move || loading.get() || filtered_loading.get())
                        on_more=Callback::new(move |()| load_active_posts.run(cursor.get_untracked()))
                    />
                </Show>
            </Show>
            {auto_more.clone().map(|more| more())}
            <Show when=move || tab.get() == Tab::Followers>
                <PeopleList
                    runtime=runtime.get_value()
                    id=page_id.get_value()
                    kind=Kind::Followers
                    total_count=followers_total
                />
            </Show>
            <Show when=move || tab.get() == Tab::Following>
                <PeopleList
                    runtime=runtime.get_value()
                    id=page_id.get_value()
                    kind=Kind::Following
                    total_count=following_total
                />
            </Show>
            <Show when=move || error.get().is_some()>
                <div class="flex items-center gap-2">
                    <crate::Note class="text-error text-xs">
                        {move || nodus_ui::capabilities::explain(error.get())}
                    </crate::Note>
                    <button
                        class="btn btn-ghost btn-xs"
                        on:click=move |_| {
                            error.set(None);
                            let after = cursor.get_untracked();
                            load_active_posts.run(after);
                        }
                    >
                        "Retry"
                    </button>
                </div>
            </Show>
        }
        .into_any()
    });

    // The metadata rows are the account's public profile fields, drawn from the account
    // already in hand for every profile, owner or visitor.
    // A cold load can finish rendering before the stored session is restored, so ownership
    // is derived from the revision signal rather than read once at construction. A profile
    // opened by a visitor never grows the reader's controls when a later session arrives
    // for a different account.
    let own_profile = Signal::derive(move || {
        runtime.get_value().revision().get();
        runtime
            .get_value()
            .session()
            .is_some_and(|session| session.account_id == page_id.get_value())
    });
    let fields = Signal::derive(move || {
        account
            .get()
            .map_or_default(|profile| profile_rows(&profile.fields))
    });
    let age_of = StoredValue::new(Callback::new(move |created_at: String| {
        crate::relative_age(&created_at, runtime.get_value().now_millis())
    }));

    let on_avatar = Callback::new(move |url: String| {
        runtime.get_value().action(
            Action::OpenMedia {
                urls: vec![url],
                index: 0,
            },
            Callback::new(|_| ()),
        );
    });

    let show_failure =
        Memo::new(move |_| account_error.get().is_some() && account.with(Option::is_none));
    let profile_signal = Signal::derive(move || {
        account.get().unwrap_or_else(|| {
            let raw_id = page_id.get_value();
            super::profile_state::rough_account(raw_id.clone(), raw_id.clone(), raw_id)
        })
    });
    let show_statuses = Signal::derive(move || shows_posts(tab.get()));
    let show_verbs = Signal::derive(move || {
        (relationship.get().is_some()
            || (runtime.get_value().session().is_some() && !relationship_failed.get()))
            && !own_profile.get()
    });
    let loading_profile = Signal::derive(move || !account_loaded.get());
    let tabs = StoredValue::new(tabs);
    let after = StoredValue::new(after);
    let current_id = move || {
        account.with_untracked(|a| {
            a.as_ref()
                .map_or_else(|| page_id.get_value(), |a| a.id.clone())
        })
    };

    view! {
        <Show
            when=move || !show_failure.get()
            fallback=move || {
                profile_failure(
                    account_error.get().unwrap_or_default(),
                    Some(retry_profile),
                )
            }
        >
            <crate::profile::ProfilePage
                account=profile_signal
                relationship=relationship
                statuses=statuses_filtered
                pinned_statuses=pinned_statuses_view
                show_statuses=show_statuses
                // Nobody follows, mutes or blocks themselves: the instance's answer
                // about a relationship with one's own account is not an offer to act.
                // While a signed-in reader awaits the relationship answer for someone
                // else, keep the fixed-height disabled placeholder row so the card
                // does not jump when the buttons resolve.
                show_verbs=show_verbs
                tabs=tabs.get_value()
                after=after.get_value()
                card=card.get_value()
                age_of=age_of.get_value()
                on_follow=Callback::new(move |(_, on): (String, bool)| {
                    toggle(
                        &runtime.get_value(),
                        Action::Follow {
                            id: current_id(),
                            on,
                        },
                        relationship,
                        busy,
                        error,
                        alive,
                    );
                })
                on_mute=Callback::new(move |(_, on): (String, bool)| {
                    toggle(
                        &runtime.get_value(),
                        Action::Mute {
                            id: current_id(),
                            on,
                        },
                        relationship,
                        busy,
                        error,
                        alive,
                    );
                })
                on_block=Callback::new(move |(_, on): (String, bool)| {
                    toggle(
                        &runtime.get_value(),
                        Action::Block {
                            id: current_id(),
                            on,
                        },
                        relationship,
                        busy,
                        error,
                        alive,
                    );
                })
                fields=fields
                owner=own_profile
                banners=runtime.get_value().profile_banners()
                on_avatar=on_avatar
                loading=loading_profile
            />
        </Show>
    }
}

#[cfg(test)]
mod tests;
