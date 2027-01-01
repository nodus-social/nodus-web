//! One row of a list, and the status card that sits inside a notification.
//!
//! Every function here renders a component from `nodus-view` and returns the string the page
//! embeds: the markup is the client's markup, this module supplies only the data and the
//! absent verbs.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Status;
use nodus_ui::media_grid::GalleryMode;

/// One status as markup: who, what, and what can be done with it.
///
/// The whole card comes from `nodus-view`, the component the client mounts, so the first
/// paint and the one after the wasm boots cannot drift. The body is rewritten here rather
/// than in the component: the emoji shortcodes are a read of the instance's emoji list, and
/// `inner_html` already carries the HTML both paints show.
#[cfg(test)]
pub fn status_card(status: &Status) -> String {
    status_card_with_gallery(status, GalleryMode::Compact)
}

/// The same card with the media gallery variant the calling surface asked for.
#[cfg(test)]
pub fn status_card_with_gallery(status: &Status, gallery: GalleryMode) -> String {
    let hosts = nodus_ui::links::hosts();
    status_card_in(status, &hosts, gallery)
}

#[cfg(test)]
fn status_card_in(
    status: &Status,
    hosts: &nodus_ui::links::LinkHosts,
    gallery: GalleryMode,
) -> String {
    let (author_path, thread_path) = paths(status, hosts);
    painted(status, hosts, &author_path, &thread_path, gallery)
}

/// The same card as a node, for a document the client adopts.
///
/// A paint that is hydrated must serve the tree the client's own card renderer builds, and
/// the client builds a component: embedding the card's markup inside `inner_html` puts one
/// element between the renderer's answer and the card the client looks for.
///
/// `viewer` is the signed-in account the document is painted for. A hydrated card carries
/// the client's own controls — the author's menu and the share button — because the client
/// mounts them and hydration walks into them; a card painted with no viewer is the plain
/// row a document with no wasm to adopt it needs.
pub fn status_card_view(status: &Status, viewer: Option<&str>, gallery: GalleryMode) -> AnyView {
    status_card_view_with_focal(status, viewer, gallery, false)
}

/// The same card with the focal-thread flag the shared `StatusCard` uses to omit the reply
/// indicator on the post whose thread is already open.
pub fn status_card_view_with_focal(
    status: &Status,
    viewer: Option<&str>,
    gallery: GalleryMode,
    is_thread_focal: bool,
) -> AnyView {
    let hosts = nodus_ui::links::hosts();
    let (author_path, thread_path) = paths(status, &hosts);
    // A hydrated card paints the client's own body wrapper, so the server's shared card must
    // carry the same press-target attributes for hydration to adopt them. The client itself
    // drops the target when this status is the one its thread route already has open.
    let on_open = viewer.map(|_| nodus_route::route::noop());
    card(
        status,
        &author_path,
        &thread_path,
        viewer,
        on_open,
        gallery,
        is_thread_focal,
    )
    .into_any()
}

/// Where a card's author and thread live, on this origin's handle addresses.
fn paths(status: &Status, hosts: &nodus_ui::links::LinkHosts) -> (String, String) {
    let inner = status.reblog.as_deref().unwrap_or(status);
    (
        hosts.account_path(&inner.account.acct),
        hosts.status_path(&inner.account.acct, &inner.id, inner.url.as_deref()),
    )
}

/// The same card for a visitor: its links stay on the instance that hosts the post.
#[cfg(test)]
pub fn status_card_public(status: &Status, host: &str, gallery: GalleryMode) -> String {
    let hosts = crate::document::link_hosts(None, Some(host));
    status_card_public_for(status, &hosts, gallery)
}

/// The visitor card with the full link hosts already resolved by the paint.
#[cfg(test)]
pub fn status_card_public_for(
    status: &Status,
    hosts: &nodus_ui::links::LinkHosts,
    gallery: GalleryMode,
) -> String {
    let (author_path, thread_path) = paths(status, hosts);
    painted(status, hosts, &author_path, &thread_path, gallery)
}

#[cfg(test)]
fn painted(
    status: &Status,
    hosts: &nodus_ui::links::LinkHosts,
    author_path: &str,
    thread_path: &str,
    gallery: GalleryMode,
) -> String {
    let hosts = hosts.clone();
    Owner::new().with(move || {
        nodus_ui::links::provide_links(hosts);
        card(status, author_path, thread_path, None, None, gallery, false).to_html()
    })
}

fn card(
    status: &Status,
    author_path: &str,
    thread_path: &str,
    viewer: Option<&str>,
    on_open: Option<Callback<String>>,
    gallery: GalleryMode,
    is_thread_focal: bool,
) -> impl IntoView {
    let mut painted = status.clone();
    // A boost renders the boosted post under the booster's name, exactly as the client
    // does: the line above the card comes from the wrapper and everything below it from
    // `reblog`. `StatusBody` runs `nodus_ui::html::prepared`, and sanitising the cloned
    // status here keeps `StatusHeader` and nested models clean too.
    nodus_ui::html::sanitize_status(&mut painted);
    let inner = painted.reblog.as_deref().map_or(&painted, |inner| inner);
    let now = now_millis();
    let age = nodus_ui::relative_age(&inner.created_at, now);
    let boosted_age = painted
        .reblog
        .as_ref()
        .map(|_| nodus_ui::relative_age(&painted.created_at, now));
    // The client draws its menu only on the reader's own statuses, so the paint answers the
    // same question with the same answer: the account id the session already carries.
    let mine = viewer.is_some_and(|viewer| viewer == inner.account.id);
    let menu_id = StoredValue::new(inner.id.clone());
    let pinned = inner.pinned.unwrap_or(false);
    // The client's first paint mounts these slots, and hydration walks into them: a card
    // without them is a different tree at the same place, which is what the framework
    // reports as an expected element that is not there.
    let menu: ChildrenFn = Arc::new(move || {
        view! {
            <Show when=move || mine>
                <nodus_ui::status_menu::StatusMenu
                    id=menu_id.get_value()
                    pinned=pinned
                    on_edit=Callback::new(|()| ())
                    on_delete=Callback::new(|()| ())
                    on_pin=Callback::new(|_| ())
                />
            </Show>
        }
        .into_any()
    });
    let share: ChildrenFn = Arc::new(|| {
        view! {
            <nodus_ui::status_share::ShareButton
                copied=Signal::derive(|| false)
                on_copy=Callback::new(|()| ())
            />
        }
        .into_any()
    });
    let before_verbs = viewer.map(|_| menu);
    let after_verbs = viewer.map(|_| share);
    // The verbs need a session, so a visitor's paint (no viewer) draws the boxes without
    // buttons: a shared link's card must not offer a press that only the browser to which
    // it hydrates could make, and the client's own card makes the same decision.
    let signed_in = viewer.is_some().then_some(nodus_route::route::noop());

    nodus_ui::status_card::StatusCard(nodus_ui::status_card::StatusCardProps {
        status: painted,
        age,
        boosted_age,
        author_path: author_path.to_owned(),
        thread_path: thread_path.to_owned(),
        on_navigate: Some(nodus_route::route::noop()),
        // A static paint has no client press target: the body stays plain rather than
        // advertising a click that cannot open anything. A hydrated paint passes the
        // target the client supplies through its own body.
        on_open,
        on_boost: signed_in,
        on_favourite: signed_in,
        on_bookmark: signed_in,
        on_reply: Some(nodus_route::route::noop()),
        before_verbs,
        after_verbs,
        on_open_media: Some(nodus_route::route::noop()),
        on_vote: Some(nodus_route::route::noop()),
        interactive: true,
        revealed_init: false,
        body: None,
        extra: None,
        // A reaction tally is a second read of the note by id, and the instance's answer
        // to whether it serves reactions at all: neither is in the status this paint
        // was handed, and a static row has nothing to press, so the row is absent.
        reactions: None,
        on_react: None,
        on_unreact: None,
        reactions_note: None,
        picker: None,
        gallery,
        is_thread_focal,
    })
}

/// Milliseconds since the Unix epoch, by this host's clock.
pub(crate) fn now_millis() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1_000.0)
}
