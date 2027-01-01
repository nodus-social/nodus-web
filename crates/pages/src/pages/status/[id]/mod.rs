//! The thread screen: what came before a status, the status, and the answers under it.
//!
//! The page owns the order and the containers; what one post *is* belongs to the caller,
//! which is what `card` is for. The client filters and offers verbs, the server paints the
//! shared read-only card, and neither of them can move a status out of the sequence by
//! painting it differently. Ages arrive through `age_of` for the same reason — this crate
//! reads no clock — and the composer arrives as a slot, because writing a reply is
//! transport.
//!
//! Statuses arrive as the caller prepares them: the server passes `content` already
//! sanitised and with its own custom emoji resolved (`render::status_card` does both); the
//! client passes the instance's HTML as received, because that is what the browser gets
//! anyway.

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::Screen;
use crate::components::CardRenderer;
use crate::media_grid::GalleryMode;
use crate::status_card::{StatusCard, StatusCardProps};
use reply_tree::{ReplyBranch, flatten_forest, forest_len, reply_forest};

pub mod public;
mod reply_tree;

/// The card a row is painted with, for as long as the page is choosing it.
type Paint = dyn Fn(Status, GalleryMode) -> AnyView + Send + Sync;

/// One row of the thread: the caller's card when it supplied one, else the read-only card.
///
/// The age is asked for only when this function draws the header itself: a caller that
/// paints its own cards already owns a clock and a way to format a stamp with it.
fn painted_row(
    status: Status,
    card: Option<&Paint>,
    age_of: Option<Callback<String, String>>,
    is_thread_focal: bool,
) -> AnyView {
    if let Some(card) = card {
        return card(status, GalleryMode::Full);
    }
    // The header shows the boosted post's age, while the line above it carries the boost's
    // own age from the wrapper.
    let created_at = status
        .reblog
        .as_ref()
        .map_or(status.created_at.as_str(), |inner| {
            inner.created_at.as_str()
        })
        .to_owned();
    let age = age_of.map_or_else(String::new, |age_of| age_of.run(created_at));
    let boosted_age = status
        .reblog
        .as_ref()
        .and_then(|_| age_of.map(|age_of| age_of.run(status.created_at.clone())));
    // A path is a string on both paints, so the addresses are built by the shared card
    // helper rather than read from a router: the server's anchors are already links.
    let mut props = StatusCardProps::read_only(status, age, boosted_age, GalleryMode::Full);
    props.is_thread_focal = is_thread_focal;
    StatusCard(props).into_any()
}

/// One thread, from its oldest ancestor to the composer at the foot.
#[component]
pub fn ThreadPage(
    /// The statuses above the focused one, oldest first.
    #[prop(into)]
    ancestors: Signal<Vec<Status>>,
    /// The status the address names.
    #[prop(into)]
    focused: Signal<Status>,
    /// The answers under it, as the caller last read them.
    #[prop(into)]
    replies: Signal<Vec<Status>>,
    /// Paints one status. Absent (the server) means the shared card without verbs.
    #[prop(optional)]
    card: Option<CardRenderer>,
    /// How old a status is, in words, from the caller's clock. Only the default card reads
    /// it; a caller that paints its own cards already owns a clock.
    #[prop(optional)]
    age_of: Option<Callback<String, String>>,
    /// The reply composer, which owns the transport this crate may not have.
    #[prop(optional_no_strip)]
    reply_slot: Option<ChildrenFn>,
    /// The screen's own foot: older replies, a pending note, a transport error.
    #[prop(optional)]
    after: Option<ChildrenFn>,
) -> impl IntoView {
    let ancestors_card = StoredValue::new(card.clone());
    let focused_card = card.clone();
    let reply_card = StoredValue::new(card);
    let reply_slot = StoredValue::new(reply_slot);
    let ancestors_rows = Memo::new(move |previous: Option<&Vec<Status>>| {
        let next = ancestors.get();
        nodus_ui::scroll_anchor::preserve_on_change(previous, &next);
        next
    });
    let focal_id = Memo::new(move |_| focused.get().id);
    let reply_rows = Memo::new(move |previous: Option<&Vec<ReplyBranch>>| {
        let current = replies.get();
        let next = reply_forest(&current, &focal_id.get());
        if let Some(previous) = previous {
            let previous_flat = flatten_forest(previous);
            let next_flat = flatten_forest(&next);
            nodus_ui::scroll_anchor::preserve_on_change(Some(&previous_flat), &next_flat);
        }
        next
    });

    view! {
        <Screen>
            <h1 class="sr-only">"Thread"</h1>
            <div class="flex flex-col" data-thread-tree="">
                <Show when=move || !ancestors_rows.with(Vec::is_empty)>
                    <div class="flex flex-col">
                        <ul
                            class="ml-3 flex flex-col gap-3 border-l-2 border-base-300 pl-3 sm:ml-5 sm:pl-4"
                            data-thread-ancestors=""
                        >
                            <For
                                each=move || ancestors_rows.get()
                                key=|status| status.id.clone()
                                let:status
                            >
                                {ancestors_card.with_value(|card| {
                                    painted_row(status, card.as_deref(), age_of, false)
                                })}
                            </For>
                        </ul>
                        <div
                            class="ml-3 h-3 border-l-2 border-base-300 sm:ml-5"
                            aria-hidden="true"
                        ></div>
                    </div>
                </Show>
                <section
                    class="rounded-box border border-primary/30 bg-base-200/20 p-2 sm:p-3"
                    data-thread-focal-frame=""
                    aria-label="Post"
                >
                    <ul class="flex flex-col gap-3" data-thread-focal="">
                        {move || painted_row(focused.get(), focused_card.as_deref(), age_of, true)}
                    </ul>
                </section>

                <Show when=move || !reply_rows.with(Vec::is_empty)>
                    <section
                        class="ml-3 border-l-2 border-base-300 pl-3 pt-2 sm:ml-5 sm:pl-4"
                        data-thread-reply-branch=""
                        aria-label="Replies"
                    >
                        <h2 class="mb-2 text-sm font-semibold opacity-70">
                            {move || {
                                let count = reply_rows.with(|rows| forest_len(rows));
                                format!("{count} replies")
                            }}
                        </h2>
                        <ul class="flex flex-col gap-3" data-thread-replies="">
                            <For each=move || reply_rows.get() key=|branch| branch.status.id.clone() let:branch>
                                {reply_card.with_value(|card| {
                                    ReplyBranchView(ReplyBranchViewProps {
                                        branch,
                                        card: card.clone(),
                                        age_of,
                                        depth: 0,
                                    })
                                })}
                            </For>
                        </ul>
                    </section>
                </Show>
            </div>

            {after.map(|after| after())}

            {reply_slot.with_value(|slot| slot.as_ref().map(|slot| slot()))}
        </Screen>
    }
}

/// One reply branch: the post card followed by an expandable list of nested replies.
#[component]
fn ReplyBranchView(
    branch: ReplyBranch,
    card: Option<CardRenderer>,
    age_of: Option<Callback<String, String>>,
    depth: usize,
) -> AnyView {
    let ReplyBranch {
        status,
        children,
        descendants,
    } = branch;
    let card_view = painted_row(status, card.as_deref(), age_of, false);
    let child_list = if children.is_empty() {
        None
    } else {
        let child_card = card.clone();
        Some(view! {
            <details
                class="ml-3 border-l-2 border-base-300 pl-3 pt-2 sm:pl-4"
                data-thread-branch=""
                open=true
            >
                <summary class="cursor-pointer select-none text-xs opacity-60 hover:opacity-100 focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary">
                    {if descendants == 1 {
                        "1 reply".to_owned()
                    } else {
                        format!("{descendants} replies")
                    }}
                </summary>
                <ul class="mt-2 flex flex-col gap-3">
                    <For each=move || children.clone() key=|child| child.status.id.clone() let:child>
                        {ReplyBranchView(ReplyBranchViewProps {
                            branch: child,
                            card: child_card.clone(),
                            age_of,
                            depth: depth.saturating_add(1),
                        })}
                    </For>
                </ul>
            </details>
        })
    };
    view! {
        <li class="flex flex-col" data-reply-depth=depth>
            {card_view}
            {child_list}
        </li>
    }
    .into_any()
}

#[cfg(test)]
mod tests;
