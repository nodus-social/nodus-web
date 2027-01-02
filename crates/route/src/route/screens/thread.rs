//! One status and its conversation.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Context, Status};

use crate::components::CardRenderer;
use crate::relative_age;

use super::super::{Runtime, ThreadSlice, ThreadTarget, live};
use super::scroll;
mod composer;
use composer::ReplyComposer;

#[cfg(test)]
mod tests;

/// Whether a thread address is the reader's own instance's view of a post.
///
/// An empty host is the session's own numbering, and an explicit host naming the session's
/// instance is that same view of it: both read through the session, which is what keeps
/// private and followers-only posts visible. Another instance, and every thread without a
/// session, is a public read.
fn reads_through_session(runtime: &Arc<dyn Runtime>, host: &str) -> bool {
    let host = host.trim();
    runtime
        .session()
        .is_some_and(|session| host.is_empty() || nodus_ui::links::same_host(&session.host, host))
}

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "the anonymous and signed-in reads share one body"
)]
pub fn ThreadScreen(
    runtime: Arc<dyn Runtime>,
    host: String,
    id: String,
    card: CardRenderer,
) -> AnyView {
    let host = host.trim().to_owned();
    let local = reads_through_session(&runtime, &host);
    if host.is_empty() && !local {
        let typed = RwSignal::new(String::new());
        let target = id.clone();
        return view! {
            <crate::pages::status::public::HostForm
                typed=Signal::derive(move || typed.get())
                on_input=Callback::new(move |value: String| typed.set(value))
                on_read=Callback::new(move |()| {
                    let host = typed.get_untracked().trim().to_owned();
                    if host.is_empty() {
                        return;
                    }
                    runtime.navigate(format!("/status/{host}/{target}"));
                })
            />
        }
        .into_any();
    }

    let seeded = runtime.context(&id);
    let initial_status = if local {
        runtime.status(&id)
    } else {
        runtime
            .public_status(&host, &id)
            .or_else(|| runtime.status(&id))
    };
    let status = RwSignal::new(initial_status);
    let has_status = Memo::new(move |_| status.with(Option::is_some));
    let ancestors = RwSignal::new(
        seeded
            .as_ref()
            .map_or_default(|context| context.ancestors.clone()),
    );
    let replies = RwSignal::new(
        seeded
            .as_ref()
            .map_or_default(|context| context.descendants.clone()),
    );
    let target = if local {
        ThreadTarget::Session(id.clone())
    } else {
        ThreadTarget::Public {
            host: host.clone(),
            id: id.clone(),
        }
    };
    let initial_meta = runtime.thread_meta(&target);
    let next = RwSignal::new(initial_meta.next);
    let pending = RwSignal::new(initial_meta.backfill_pending);
    let ready = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let loading_older = RwSignal::new(false);
    let refreshing = RwSignal::new(false);
    let poll_attempt = RwSignal::new(0_u32);
    let poll_stopped = RwSignal::new(false);
    let alive = crate::Alive::new();

    let load_id = id.clone();
    let load_host = host.clone();
    let load_target = target.clone();
    let load_status = {
        let runtime = Arc::clone(&runtime);
        let browse_host = host.clone();
        let browse_id = id.clone();
        Callback::new(move |()| {
            let runtime = Arc::clone(&runtime);
            let browse_runtime = Arc::clone(&runtime);
            let browse_host = browse_host.clone();
            let browse_id = browse_id.clone();
            let status_done = Callback::new(move |result: Result<Status, String>| {
                alive.if_alive(|| match result {
                    Ok(found) => {
                        if !local {
                            browse_runtime.note_browse(
                                "status",
                                browse_host.clone(),
                                browse_id.clone(),
                                Some(found.account.acct.clone()),
                                found.url.clone(),
                            );
                        }
                        status.set(Some(found));
                        error.set(None);
                    }
                    Err(message) => error.set(Some(message)),
                });
            });
            let meta_runtime = Arc::clone(&runtime);
            let meta_target = load_target.clone();
            let context_done = Callback::new(move |result: Result<Context, String>| {
                alive.if_alive(|| {
                    match result {
                        Ok(context) => {
                            ancestors.set(context.ancestors);
                            replies.set(context.descendants);
                            let meta = meta_runtime.thread_meta(&meta_target);
                            next.set(meta.next);
                            pending.set(meta.backfill_pending);
                        }
                        Err(message) => error.set(Some(message)),
                    }
                    ready.set(true);
                });
            });
            if local {
                runtime.load_thread(load_id.clone(), status_done, context_done);
            } else {
                runtime.load_public_thread(
                    load_host.clone(),
                    load_id.clone(),
                    status_done,
                    context_done,
                );
            }
        })
    };
    let prefetched = status.get_untracked().is_some() && seeded.is_some();
    if prefetched {
        ready.set(true);
    } else {
        Effect::new(move |_| load_status.run(()));
    }

    let older_target = target.clone();
    let older_runtime = Arc::clone(&runtime);
    let older_then_refresh = RwSignal::new(false);
    let refresh_slot: StoredValue<Option<Callback<()>>> = StoredValue::new(None);
    let load_older = Callback::new(move |cursor: Option<String>| {
        let Some(cursor) = cursor else {
            return;
        };
        if !alive.is_alive() || loading_older.get_untracked() || refreshing.get_untracked() {
            return;
        }
        loading_older.set(true);
        error.set(None);
        let target = older_target.clone();
        let runtime = Arc::clone(&older_runtime);
        let done = Callback::new(move |result: Result<ThreadSlice, String>| {
            alive.if_alive(|| {
                loading_older.set(false);
                match result {
                    Ok(slice) => {
                        let ThreadSlice {
                            descendants, meta, ..
                        } = slice;
                        let empty = descendants.is_empty();
                        replies.update(|held| {
                            live::prepend_older_statuses(held, descendants);
                        });
                        next.set(live::cursor_after_page(
                            next.get_untracked(),
                            meta.next,
                            empty,
                            meta.backfill_pending,
                        ));
                        pending.set(meta.backfill_pending);
                    }
                    Err(message) => error.set(Some(message)),
                }
                if older_then_refresh.get_untracked() && !loading_older.get_untracked() {
                    older_then_refresh.set(false);
                    if let Some(refresh) = refresh_slot.get_value() {
                        refresh.run(());
                    }
                }
            });
        });
        runtime.load_thread_slice(target, Some(cursor), done);
    });

    let refresh_target = target.clone();
    let refresh_runtime = Arc::clone(&runtime);
    let refresh_id = id.clone();
    let refresh_host = host.clone();
    let refresh_queued = RwSignal::new(false);
    let refresh = Callback::new(move |()| {
        if !alive.is_alive() {
            return;
        }
        if loading_older.get_untracked() {
            older_then_refresh.set(true);
            return;
        }
        if refreshing.get_untracked() {
            refresh_queued.set(true);
            return;
        }
        refreshing.set(true);
        let meta_runtime = Arc::clone(&refresh_runtime);
        let meta_target = refresh_target.clone();
        let status_done = Callback::new(move |result: Result<Status, String>| {
            alive.if_alive(|| match result {
                Ok(found) => {
                    status.set(Some(found));
                    error.set(None);
                }
                Err(message) => error.set(Some(message)),
            });
        });
        let context_done = Callback::new(move |result: Result<Context, String>| {
            alive.if_alive(|| {
                refreshing.set(false);
                match result {
                    Ok(context) => {
                        ancestors.set(context.ancestors);
                        replies.update(|held| {
                            live::append_unique_statuses(held, context.descendants);
                        });
                        let meta = meta_runtime.thread_meta(&meta_target);
                        if next.get_untracked().is_none() {
                            next.set(meta.next);
                        }
                        pending.set(meta.backfill_pending);
                        error.set(None);
                    }
                    Err(message) => {
                        pending.set(false);
                        poll_stopped.set(true);
                        error.set(Some(message));
                    }
                }
                poll_attempt.update(|attempt| *attempt = attempt.saturating_add(1));
                if refresh_queued.get_untracked() {
                    refresh_queued.set(false);
                    if let Some(again) = refresh_slot.get_value() {
                        again.run(());
                    }
                }
            });
        });
        if local {
            refresh_runtime.load_thread(refresh_id.clone(), status_done, context_done);
        } else {
            refresh_runtime.load_public_thread(
                refresh_host.clone(),
                refresh_id.clone(),
                status_done,
                context_done,
            );
        }
    });
    refresh_slot.set_value(Some(refresh));

    let poll_runtime = Arc::clone(&runtime);
    Effect::new(move |_| {
        if !pending.get() || poll_stopped.get() || !alive.is_alive() {
            return;
        }
        let attempt = poll_attempt.get();
        let Some(delay_ms) = live::next_backfill_poll_ms(attempt, false) else {
            return;
        };
        poll_runtime.after(
            delay_ms,
            Callback::new(move |()| {
                alive.if_alive(|| {
                    if pending.get_untracked() && !poll_stopped.get_untracked() {
                        refresh.run(());
                    }
                });
            }),
        );
    });

    let stop_topic = runtime.watch_topic(
        &format!("thread:{id}"),
        Callback::new(move |()| {
            alive.if_alive(|| {
                poll_stopped.set(false);
                poll_attempt.set(0);
                refresh.run(());
            });
        }),
    );
    if let Some(stop) = stop_topic {
        on_cleanup(move || stop.run(()));
    }

    let stop_watch = runtime.watch_status_updates(Callback::new(move |incoming: Status| {
        alive.if_alive(|| {
            let mut focal = status.get_untracked();
            let mut chain = ancestors.get_untracked();
            let mut answers = replies.get_untracked();
            if live::apply_thread_update(&mut focal, &mut chain, &mut answers, incoming) {
                status.set(focal);
                ancestors.set(chain);
                replies.set(answers);
            }
        });
    }));
    if let Some(stop) = stop_watch {
        on_cleanup(move || stop.run(()));
    }

    let reveal_runtime = Arc::clone(&runtime);
    let focal_revealed = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        let Some(current) = status.get() else {
            return;
        };
        if ancestors.with(Vec::is_empty) {
            return;
        }
        if focal_revealed.get_untracked().as_deref() == Some(current.id.as_str()) {
            return;
        }
        if reveal_runtime.scroll_restore_pending() {
            return;
        }
        focal_revealed.set(Some(current.id.clone()));
        reveal_runtime.reveal_thread_focal();
    });

    let next_cell = scroll::cursor_cell(Signal::derive(move || next.get()));
    let auto_more = runtime.infinite_more(
        Signal::derive(move || {
            ready.get() && next.get().is_some() && !loading_older.get() && !refreshing.get()
        }),
        scroll::ask(alive, &next_cell, load_older),
    );
    let after: ChildrenFn = Arc::new(move || {
        let auto_more = auto_more.clone();
        view! {
            <Show when=move || next.get().is_some()>
                <button
                    class="btn btn-ghost btn-sm w-full"
                    disabled=move || loading_older.get() || refreshing.get()
                    on:click=move |_| load_older.run(next.get_untracked())
                >
                    "Load older replies"
                </button>
            </Show>
            {auto_more.clone().map(|more| more())}
            <Show when=move || error.get().is_some()>
                <crate::Note class="text-error text-xs">
                    {move || nodus_ui::capabilities::explain(error.get())}
                </crate::Note>
            </Show>
        }
        .into_any()
    });

    let age_of = Callback::new({
        let runtime = Arc::clone(&runtime);
        move |created: String| relative_age(&created, runtime.now_millis())
    });
    let reply_slot = runtime.session().is_some().then(|| {
        runtime.reply_composer(id.clone(), replies).unwrap_or_else(|| {
            Arc::new({
                let runtime = Arc::clone(&runtime);
                let parent = id.clone();
                move || {
                    view! {
                        <ReplyComposer runtime=Arc::clone(&runtime) parent=parent.clone() replies=replies />
                    }
                    .into_any()
                }
            })
        })
    });
    let card = StoredValue::new(card);
    let reply_slot: StoredValue<Option<ChildrenFn>> = StoredValue::new(reply_slot);
    let after = StoredValue::new(after);
    let age_of = StoredValue::new(age_of);

    view! {
        <Show
            when=move || has_status.get()
            fallback=move || {
                view! {
                    <crate::Screen>
                        <h1 class="text-lg font-semibold">"Thread"</h1>
                        <Show when=move || error.get().is_some()>
                            <crate::Note class="text-error text-xs">
                                {move || nodus_ui::capabilities::explain(error.get())}
                            </crate::Note>
                        </Show>
                    </crate::Screen>
                }
                .into_any()
            }
        >
            {move || {
                let card = card.get_value();
                let reply_slot = reply_slot.get_value();
                let after = after.get_value();
                let age_of = age_of.get_value();
                let first = status.get_untracked();
                first.map(|fallback| {
                    let focused = Signal::derive(move || {
                        status.get().unwrap_or_else(|| fallback.clone())
                    });
                    view! {
                        <crate::thread::ThreadPage
                            ancestors=ancestors
                            focused=focused
                            replies=replies
                            card=card.clone()
                            age_of=age_of
                            reply_slot=reply_slot.clone()
                            after=after
                        />
                    }
                })
            }}
        </Show>
    }
    .into_any()
}
