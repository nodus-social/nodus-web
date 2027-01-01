//! A timeline: the list, its keys, its empty state and its "Load more".
//!
//! What is *not* here is the post. The client cards carry verbs, a filter verdict, a media
//! viewer and a clock; the server cards carry none of that. That disagreement is real, so it
//! is expressed once, as a [`CardRenderer`] the page calls, rather than twice as two lists.

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::components::card_renderer::CardRenderer;
use nodus_ui::boost_group::{BoostGroups, BufferedStatuses, dedupe_boosted_statuses};

pub mod banner;

/// A list of statuses, in the order the caller gave them.
///
/// The key is the status id: a keyed list with a duplicate key is a Leptos panic, not a
/// cosmetic bug, so callers must dedupe before handing the vector over.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "the renderer is cloned into a StoredValue, which copies the Arc, not moves the prop"
)]
pub fn StatusList(
    items: Signal<Vec<Status>>,
    card: CardRenderer,
    /// Whether a page is in flight for more, which disables the footer button.
    #[prop(into)]
    loading: Signal<bool>,
    /// Whether there is an older page to ask for.
    #[prop(into)]
    more: Signal<bool>,
    #[prop(optional_no_strip)] on_more: Option<Callback<()>>,
    /// A platform trigger for the next page, rendered below the button.
    #[prop(optional_no_strip)]
    auto_more: Option<ChildrenFn>,
    /// Said instead of the list when there is nothing to show and nothing coming.
    #[prop(optional, into)]
    empty: Option<String>,
    /// Whether this list paints its own empty note. A page with a richer empty state (a
    /// card, a loading flag, an error) turns this off and paints it above the list.
    #[prop(default = true)]
    show_empty: bool,
) -> impl IntoView {
    // `StoredValue`: the renderer is called inside `<For>`, whose children closure must be
    // `Fn`; an `Arc` moved into it would be consumed by the first row.
    let card = StoredValue::new(std::sync::Arc::clone(&card));
    // `StoredValue`: the empty note is read inside a `fallback` closure, and a `String`
    // moved into it would make that closure `FnOnce`, which `Show` does not accept.
    let note = StoredValue::new(empty);

    let has_items = Memo::new(move |_| !items.with(Vec::is_empty));
    // The memo recomputes before `<For>` reconciles its rows, so the anchor still sees the
    // old layout and the scheduled frame runs once the inserted rows are in the DOM. Buffer
    // duplicates are collapsed before the keyed list so two boosts of one post share a key.
    let anchored_items = Memo::new(move |previous: Option<&BufferedStatuses>| {
        let current = items.get();
        let next = dedupe_boosted_statuses(&current);
        if let Some(previous) = previous {
            nodus_ui::scroll_anchor::preserve_on_change(Some(&previous.items), &next.items);
        }
        next
    });
    let boost_groups: Signal<BoostGroups> =
        Signal::derive(move || anchored_items.with(|view| view.groups.clone()));
    provide_context(boost_groups);

    view! {
        <Show
            when=move || has_items.get()
            fallback=move || {
                if !show_empty {
                    return ().into_any();
                }
                view! {
                    <p class="text-sm opacity-60">
                        {move || {
                            note.try_with_value(Clone::clone)
                                .flatten()
                                .unwrap_or_else(|| "Nothing here yet.".to_owned())
                        }}
                    </p>
                }
                .into_any()
            }
        >
            <ul class="flex flex-col gap-2">
                <For each=move || anchored_items.with(|view| view.items.clone()) key=|status| status.id.clone() let:status>
                    {card.with_value(|card| card(status, nodus_ui::media_grid::GalleryMode::Compact))}
                </For>
            </ul>
        </Show>
        <Show when=move || more.get()>
            <div class="flex justify-center py-2">
                <button
                    class="btn btn-sm"
                    disabled=move || loading.get()
                    on:click=move |_| {
                        if let Some(more) = on_more {
                            more.run(());
                        }
                    }
                >
                    {move || if loading.get() { "Loading…" } else { "Load more" }}
                </button>
            </div>
        </Show>
        {auto_more.map(|more| more())}
    }
}

/// The composer and the tab strip as the server paints them before wasm arrives.
///
/// Inert on purpose: the wasm mount replaces this tree before the reader can type, and a
/// control that pretends to work is worse than one that plainly waits.
/// A column of already-painted cards, with the server's cursor button.
///
/// `cards` is the output of [`crate::status_card::StatusCard`], one per row: the server has
/// the data but not the wasm, so it paints the rows first and wraps them in the same column
/// the mounted client uses. When there is no cursor the button is absent rather than inert.
#[component]
pub fn StatusColumn(
    #[prop(into)] cards: String,
    #[prop(optional, into)] cursor: Option<String>,
) -> impl IntoView {
    view! {
        <ul class="flex flex-col gap-2" inner_html=cards></ul>
        {cursor.map(|cursor| {
            view! {
                <button class="btn btn-ghost btn-sm w-full" data-cursor=cursor>
                    "Load more"
                </button>
            }
        })}
    }
}

/// One timeline, whatever feeds it: its composer slot, title, tabs, states and list.
///
/// Home, Local and Federated all paint this same frame. The caller supplies the rows and
/// the tab strip; the page owns the spacing, the error alert and the empty card, so a
/// timeline cannot drift from its siblings.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn TimelinePage(
    #[prop(into)] title: String,
    #[prop(into)] description: String,
    #[prop(into)] empty_note: String,
    /// The composer and the timeline switch, above the title.
    #[prop(optional_no_strip)]
    header: Option<ChildrenFn>,
    /// An announcement or follow-request banner, above the rows.
    #[prop(optional_no_strip)]
    banner: Option<ChildrenFn>,
    /// Secondary switches beside the title, when the timeline has any.
    #[prop(optional_no_strip)]
    tabs: Option<ChildrenFn>,
    #[prop(into)] error: Signal<Option<String>>,
    #[prop(into)] loading: Signal<bool>,
    /// Whether the selected list has rows.
    #[prop(into)]
    has_items: Signal<bool>,
    children: ChildrenFn,
) -> impl IntoView {
    let header = header.map(|header| header());
    let banner = banner.map(|banner| banner());
    let tabs = tabs.map(|tabs| tabs());
    let note = StoredValue::new(empty_note);
    let rows = children();

    view! {
        <crate::Screen>
            <div class="flex flex-col gap-2">{header}</div>

            <div class="mb-5 flex flex-wrap items-end justify-between gap-3">
                <crate::PageHeader title=title description=description/>
                {tabs}
            </div>

            {banner}

            <Show when=move || error.get().is_some()>
                <div class="alert alert-error py-2 text-sm" role="alert">
                    <span>{move || error.get().unwrap_or_default()}</span>
                </div>
            </Show>

            <Show when=move || {
                loading.get() && !has_items.get() && error.get().is_none()
            }>
                <nodus_ui::StatusCardSkeletonList count=3/>
            </Show>

            // The empty card waits for `!loading` so cold/SSR paints show skeletons instead.
            <Show when=move || {
                !loading.get() && !has_items.get() && error.get().is_none()
            }>
                <div class="card border border-base-300 bg-base-100">
                    <div class="card-body items-center p-6 text-center">
                        <h2 class="card-title text-base">"Nothing Here Yet"</h2>
                        <p class="text-sm opacity-70">{move || note.try_with_value(Clone::clone).unwrap_or_default()}</p>
                    </div>
                </div>
            </Show>

            {rows}
        </crate::Screen>
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use leptos::prelude::{
        CustomAttribute as _, ElementChild, IntoAny, Owner, RenderHtml as _, Signal,
    };
    use leptos::view;
    use nodus_client_core::model::{Account, Status, Visibility};

    use super::{StatusList, StatusListProps};
    use crate::components::card_renderer::CardRenderer;

    fn account() -> Account {
        Account {
            id: "1".to_owned(),
            acct: "ada@example.org".to_owned(),
            display_name: "Ada".to_owned(),
            note: String::new(),
            avatar: String::new(),
            avatar_meta: None,
            created_at: None,
            language: None,
            location: None,
            birthday: None,
            avatar_blurhash: None,
            banner_blurhash: None,
            header: String::new(),
            header_meta: None,
            bot: false,
            locked: false,
            followers_count: 0,
            following_count: 0,
            statuses_count: 0,
            last_status_at: None,
            discoverable: None,
            indexable: None,
            noindex: None,
            fields: Vec::new(),
            also_known_as: Vec::new(),
            moved_to: None,
            emojis: Vec::new(),
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        }
    }

    fn status(id: &str) -> Status {
        Status {
            id: id.to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: format!("<p>{id}</p>"),
            visibility: Visibility::Public,
            account: account(),
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: None,
            quote: None,
            in_reply_to_id: None,
            group_id: None,
            emojis: Vec::new(),
            url: None,
            sensitive: false,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: Vec::new(),
            mentions: Vec::new(),
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        }
    }

    #[test]
    fn a_timeline_list_paints_every_row_with_its_status_anchor_id() {
        let items = vec![status("3"), status("2"), status("1")];
        let card: CardRenderer = Arc::new(|status, _gallery| {
            let attr_id = status.id.clone();
            let text_id = status.id;
            view! { <li data-status-id=attr_id>{text_id}</li> }.into_any()
        });
        let html = Owner::new().with(|| {
            StatusList(StatusListProps {
                items: Signal::derive(move || items.clone()),
                card,
                loading: Signal::stored(false),
                more: Signal::stored(false),
                on_more: None,
                auto_more: None,
                empty: None,
                show_empty: true,
            })
            .to_html()
        });

        let first = html.find(r#"data-status-id="3""#).expect("head row");
        let second = html.find(r#"data-status-id="2""#).expect("second row");
        let third = html.find(r#"data-status-id="1""#).expect("third row");
        assert!(first < second && second < third, "{html}");
    }

    #[test]
    fn buffer_dedupes_boosts_of_the_same_post_and_keeps_newest_wrapper() {
        let mut original = status("orig");
        original.account.acct = "author@remote.test".to_owned();
        let mut older = status("boost-older");
        older.created_at = "2026-01-01T02:00:00Z".to_owned();
        older.account.acct = "alice@remote.test".to_owned();
        older.reblog = Some(Box::new(original.clone()));
        let mut newer = status("boost-newer");
        newer.created_at = "2026-01-01T03:00:00Z".to_owned();
        newer.account.acct = "bob@remote.test".to_owned();
        newer.reblog = Some(Box::new(original));
        let items = vec![newer, older];
        let card: CardRenderer = Arc::new(|status, _gallery| {
            let id = status.id;
            let attr_id = id.clone();
            view! { <li data-status-id=attr_id>{id}</li> }.into_any()
        });
        let html = Owner::new().with(|| {
            StatusList(StatusListProps {
                items: Signal::derive(move || items.clone()),
                card,
                loading: Signal::stored(false),
                more: Signal::stored(false),
                on_more: None,
                auto_more: None,
                empty: None,
                show_empty: true,
            })
            .to_html()
        });
        assert!(html.contains(r#"data-status-id="boost-newer""#), "{html}");
        assert!(!html.contains(r#"data-status-id="boost-older""#), "{html}");
        assert_eq!(html.matches("data-status-id=").count(), 1, "{html}");
    }

    #[test]
    fn a_deduped_boost_group_reaches_the_shared_card() {
        let original = status("orig");
        let mut older = status("boost-older");
        older.created_at = "2026-01-01T02:00:00Z".to_owned();
        older.account.id = "alice-id".to_owned();
        older.account.acct = "alice@remote.test".to_owned();
        older.reblog = Some(Box::new(original.clone()));
        let mut newer = status("boost-newer");
        newer.created_at = "2026-01-01T03:00:00Z".to_owned();
        newer.account.id = "bob-id".to_owned();
        newer.account.acct = "bob@remote.test".to_owned();
        newer.reblog = Some(Box::new(original));
        let items = vec![newer, older];
        let card: CardRenderer = Arc::new(|status, gallery| {
            nodus_ui::status_card::StatusCard(nodus_ui::status_card::StatusCardProps::read_only(
                status,
                "1h".to_owned(),
                Some("10m".to_owned()),
                gallery,
            ))
            .into_any()
        });
        let html = Owner::new().with(|| {
            StatusList(StatusListProps {
                items: Signal::derive(move || items.clone()),
                card,
                loading: Signal::stored(false),
                more: Signal::stored(false),
                on_more: None,
                auto_more: None,
                empty: None,
                show_empty: true,
            })
            .to_html()
        });
        assert!(html.contains("Boosted by 2 people"), "{html}");
        assert!(html.contains("@bob@remote.test"), "{html}");
        assert!(html.contains("@alice@remote.test"), "{html}");
        assert_eq!(html.matches("data-status-id=").count(), 1, "{html}");
    }
}
