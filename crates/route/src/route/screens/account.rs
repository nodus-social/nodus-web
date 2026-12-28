//! One account: who they are, whether we follow them, and what they posted.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Relationship};

use crate::chrome::LoadMore;
use crate::components::CardRenderer;
use crate::pages::people::Kind;

use super::super::{Action, BACKFILL_POLL_MS, Runtime, TimelineKind, live};
use super::people::PeopleList;
use super::profile_state::failure as profile_failure;
use super::scroll;
mod support;
mod tab;

pub(super) use support::profile_rows;
use support::toggle;
use tab::Tab;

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
    let account_loaded = RwSignal::new(account.get_untracked().is_some());
    let account_error = RwSignal::new(None::<String>);
    let profile_requested = RwSignal::new(false);
    let tab = RwSignal::new(Tab::from_profile_tab(initial_tab));
    let post_filter = RwSignal::new(super::post_controls::PostFilter::All);
    let post_sort = RwSignal::new(super::post_controls::PostSort::Newest);
    let (loading, set_loading) = signal(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();

    let kind = StoredValue::new(TimelineKind::Account(id.clone()));
    let snapshot = Signal::derive(move || {
        runtime.get_value().revision().get();
        runtime.get_value().timeline(&kind.get_value())
    });
    let statuses = Signal::derive(move || snapshot.get().items);
    let statuses_total = Signal::derive(move || statuses.with(Vec::len));
    let statuses_filtered = Signal::derive(move || {
        super::post_controls::filter_and_sort(statuses.get(), post_filter.get(), post_sort.get())
    });
    let statuses_shown = Signal::derive(move || statuses_filtered.with(Vec::len));
    let cursor = Signal::derive(move || snapshot.get().cursor);
    let pending = Signal::derive(move || {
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

    let poll_tick = RwSignal::new(0_u32);
    let refresh_posts = Callback::new(move |()| {
        if posts_pending.get_untracked() {
            poll_tick.update(|tick| *tick = tick.wrapping_add(1));
            return;
        }
        posts_pending.set(true);
        let done = Callback::new(move |result: Result<(), String>| {
            alive.if_alive(|| {
                posts_pending.set(false);
                match result {
                    Ok(()) => error.set(None),
                    Err(message) => error.set(Some(message)),
                }
                poll_tick.update(|tick| *tick = tick.wrapping_add(1));
            });
        });
        runtime
            .get_value()
            .load_timeline(kind.get_value(), None, done);
    });

    Effect::new(move |_| {
        if !pending.get() || !alive.is_alive() {
            return;
        }
        let _ = poll_tick.get();
        runtime.get_value().after(
            BACKFILL_POLL_MS,
            Callback::new(move |()| {
                alive.if_alive(|| refresh_posts.run(()));
            }),
        );
    });

    let watched_id = id.clone();
    let stop_watch = runtime.get_value().watch_status_updates(Callback::new(
        move |incoming: nodus_client_core::model::Status| {
            alive.if_alive(|| {
                if live::authored_by(&incoming, &watched_id) {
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
                    Ok(found) => relationship.set(found),
                    // A profile whose relationship could not be read has no verbs worth
                    // drawing: three dead buttons read as "this account cannot be acted
                    // on", which is a claim, and the wrong one. The reason is shown
                    // instead, and the header keeps only what is true.
                    Err(message) => {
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
        if !held.held && !held.unavailable && !posts_loaded.get_untracked() {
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
        load_posts.run(None);
    });

    // The timelines' scroll trigger: it asks for the next page at the viewport while the
    // Posts tab holds a cursor and no read is in flight or failed. The button stays below.
    let next = scroll::cursor_cell(cursor);
    let auto_more = runtime.get_value().infinite_more(
        Signal::derive(move || {
            tab.get() == Tab::Posts
                && posts_loaded.get()
                && cursor.get().is_some()
                && !loading.get()
                && !posts_pending.get()
                && error.get().is_none()
                && posts_error.get().is_none()
        }),
        scroll::ask(alive, &next, load_posts),
    );

    let page_id_for_tabs = StoredValue::new(id.clone());
    let base_href = Signal::derive(move || {
        account.get().map_or_else(
            || format!("/accounts/{}", page_id_for_tabs.get_value()),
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
                {Tab::ALL.into_iter().map(|which| {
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

    let page_id = StoredValue::new(id);
    let after: ChildrenFn = Arc::new(move || {
        view! {
            <Show when=move || tab.get() == Tab::Posts>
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
                        loading=Signal::derive(move || loading.get())
                        on_more=Callback::new(move |()| load_posts.run(cursor.get_untracked()))
                    />
                </Show>
                <Show when=move || pending.get()>
                    <p class="text-xs opacity-60">"Loading older posts…"</p>
                </Show>
            </Show>
            {auto_more.clone().map(|more| more())}
            <Show when=move || tab.get() == Tab::Followers>
                <PeopleList
                    runtime=runtime.get_value()
                    id=page_id.get_value()
                    kind=Kind::Followers
                />
            </Show>
            <Show when=move || tab.get() == Tab::Following>
                <PeopleList
                    runtime=runtime.get_value()
                    id=page_id.get_value()
                    kind=Kind::Following
                />
            </Show>
            <Show when=move || error.get().is_some()>
                <crate::Note class="text-error text-xs">
                    {move || nodus_ui::capabilities::explain(error.get())}
                </crate::Note>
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
            .map(|profile| profile_rows(&profile.fields))
            .unwrap_or_default()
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

    view! {
        {move || {
            if let Some(message) = account_error.get() {
                if account.get().is_none() {
                    return profile_failure(message, Some(retry_profile));
                }
            }
            let profile = account.get().unwrap_or_else(|| {
                let raw_id = page_id.get_value();
                super::profile_state::rough_account(raw_id.clone(), raw_id.clone(), raw_id)
            });
            let id = profile.id.clone();
            // The owner gets a door into Settings, where the account pictures are edited;
            // nobody edits on the page itself.
            let owner = own_profile.get();
            view! {
                <crate::profile::ProfilePage
                    account=profile
                    relationship=relationship.get()
                    statuses=statuses_filtered
                    show_statuses=tab.get() == Tab::Posts
                    // Nobody follows, mutes or blocks themselves: the instance's answer
                    // about a relationship with one's own account is not an offer to act.
                    show_verbs=relationship.get().is_some() && !own_profile.get()
                    tabs=tabs.clone()
                    after=after.clone()
                    card=card.get_value()
                    age_of=age_of.get_value()
                    on_follow=Callback::new({
                        let id = id.clone();
                        move |(_, on): (String, bool)| {
                            toggle(
                                &runtime.get_value(),
                                Action::Follow { id: id.clone(), on },
                                relationship,
                                busy,
                                error,
                                alive,
                            );
                        }
                    })
                    on_mute=Callback::new({
                        let id = id.clone();
                        move |(_, on): (String, bool)| {
                            toggle(
                                &runtime.get_value(),
                                Action::Mute { id: id.clone(), on },
                                relationship,
                                busy,
                                error,
                                alive,
                            );
                        }
                    })
                    on_block=Callback::new({
                        let id = id.clone();
                        move |(_, on): (String, bool)| {
                            toggle(
                                &runtime.get_value(),
                                Action::Block { id: id.clone(), on },
                                relationship,
                                busy,
                                error,
                                alive,
                            );
                        }
                    })
                    fields=fields
                    owner=owner
                    banners=runtime.get_value().profile_banners()
                    on_avatar=on_avatar
                />
            }
            .into_any()
        }}
    }
}

#[cfg(test)]
mod tests;
