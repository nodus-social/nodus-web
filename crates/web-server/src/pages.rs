//! What each address asks the instance for, and how that becomes a page.
//!
//! One function per family of URLs — a list page, an entity (account or thread), the saved
//! shelves, search — so `main.rs` stays a router: it decides *which* reader runs, this module
//! decides what the answer looks like.

use leptos::prelude::Owner;
use std::sync::Arc;

use nodus_client_core::model::ProfilePostFilter;
use nodus_state::page::{PageEntry, PageItems, PageKind};
use nodus_ui::session_style::SessionStyle;
use nodus_web::shared::router::{ProfileTab, Route};
use nodus_web::shared::screens::{Screen, ScreenKind};

use crate::mastodon::{Client, ProfilePage, StatusPage};
use crate::{PAGE, document, runtime::StaticRuntime};

/// The server's card painter: the shared `StatusCard` tree, with no client controls.
fn card() -> nodus_ui::components::card_renderer::CardRenderer {
    std::sync::Arc::new(
        |status: nodus_client_core::model::Status, gallery: nodus_ui::media_grid::GalleryMode| {
            crate::rows::status_card_view(&status, None, gallery)
        },
    )
}

/// The thread page's card painter: no controls, and the focal post suppresses the reply
/// indicator that marks replies in timelines.
fn thread_card(focal_id: String) -> nodus_ui::components::card_renderer::CardRenderer {
    std::sync::Arc::new(
        move |status: nodus_client_core::model::Status,
              gallery: nodus_ui::media_grid::GalleryMode| {
            let inner = status.reblog.as_deref().unwrap_or(&status);
            let is_thread_focal = inner.id == focal_id;
            crate::rows::status_card_view_with_focal(&status, None, gallery, is_thread_focal)
        },
    )
}

/// Renders a component tree to the string the document embeds.
///
/// The closure is not a convenience: a component's body runs when it is *called*, and a
/// `For` inside that body asks `Owner::current()` while it renders. Building the props and
/// the component inside `Owner::new().with(..)` is what keeps that answer non-empty —
/// `painted(Page(props))` would build the page before the owner exists and panic with
/// "no reactive owner" the first time a list had a row in it.
#[cfg(test)]
fn painted<V: leptos::IntoView>(view: impl FnOnce() -> V) -> String {
    painted_with_web(document::instance_host().as_deref(), None, None, view)
}

fn painted_with_web<V: leptos::IntoView>(
    web_host: Option<&str>,
    reader: Option<&document::Reader>,
    source_host: Option<&str>,
    view: impl FnOnce() -> V,
) -> String {
    crate::prepare_render();
    Owner::new().with(|| {
        document::provide_links_for_web(web_host, reader, source_host);
        view().to_html()
    })
}

/// Paints with an explicit Nodus host so a test can pin the link rule without env.
fn painted_with_web_host<V: leptos::IntoView>(
    web_host: Option<&str>,
    source_host: Option<&str>,
    view: impl FnOnce() -> V,
) -> String {
    painted_with_web(web_host, None, source_host, view)
}

/// Renders a shell paint with `reader`'s capability answer in scope.
///
/// The same answer [`document::with_serves`] gives the hand-painted chrome: the shell's
/// frame and route gates read it, so a paint that omitted the context would draw permissive
/// doors the browser's first frame will not when the island carries this reader's answer.
fn painted_shell<V: leptos::IntoView>(
    reader: &document::Reader,
    view: impl FnOnce() -> V,
) -> String {
    crate::prepare_render();
    document::with_serves(Some(reader), |_| view().to_html())
}

/// A read-only screen painted by the shared shell tree.
///
/// The seed carries the fetched page and the reader, the route is the one the client
/// resolves from the same path, and the cards are the client's own view, so the nodes the
/// browser adopts are the nodes the client would have mounted. The switch decides only
/// whether the document advertises adoption, never what is painted.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched page, style, and switch"
)]
fn render_shell_pages_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    title: &str,
    route: Route,
    kind: PageKind,
    entry: PageEntry,
    island: serde_json::Value,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    let (staff, notices) = document::shell_answers(reader, staff);
    let seed = nodus_shell::ShellSeed {
        signed_in: true,
        path: path.to_owned(),
        profile: Some(reader.card()),
        style: style.cloned(),
        staff,
        notices,
        ..nodus_shell::ShellSeed::default()
    };
    let runtime = StaticRuntime::pages_for(reader, [(kind, entry)]);
    let viewer = reader.account_id.clone();
    let body = painted_shell(reader, || {
        let card: nodus_ui::components::card_renderer::CardRenderer =
            Arc::new(move |status, gallery| {
                crate::rows::status_card_view(&status, Some(&viewer), gallery)
            });
        nodus_shell::ShellPage(nodus_shell::ShellPageProps {
            seed: seed.clone(),
            runtime,
            route: leptos::prelude::Signal::stored(route),
            card,
            // The screen draws its own `PageHeader`; shared chrome would name it twice.
            header: None,
            on_home: None,
            staff: None,
            notices: None,
            // The host has no navigation to answer: the paint is the only screen.
            screen: None,
            // No transport, so no published banners: the browser adds them after its read.
            published: None,
            signed_in: None,
            path: None,
            sidebar: None,
            style: None,
            profile: None,
            editor: None,
            on_save: None,
            on_cancel: None,
            on_pick: None,
            notice: None,
        })
    });
    document::page_of_shell(
        assets,
        reader,
        title,
        &body,
        Some(island.to_string()),
        style,
        &seed,
        hydrated,
    )
}

#[allow(dead_code)]
pub(crate) fn render_thread(
    assets: &document::Assets,
    acct: &str,
    staff: bool,
    status: &nodus_client_core::model::Status,
    context: &nodus_client_core::model::Context,
) -> String {
    render_thread_with_style(
        assets,
        &document::Reader::of_handle(acct),
        staff,
        status,
        context,
        None,
    )
}

pub(crate) fn render_thread_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    status: &nodus_client_core::model::Status,
    context: &nodus_client_core::model::Context,
    style: Option<&SessionStyle>,
) -> String {
    let mut status = status.clone();
    nodus_ui::html::sanitize_status(&mut status);
    let mut context = context.clone();
    for ancestor in &mut context.ancestors {
        nodus_ui::html::sanitize_status(ancestor);
    }
    for descendant in &mut context.descendants {
        nodus_ui::html::sanitize_status(descendant);
    }
    render_thread_for_reader(
        assets, staff, reader, &status, &context, style, None, None, false,
    )
}

/// A signed-in thread paint carrying the page cursor and pending state from the origin.
#[expect(
    clippy::too_many_arguments,
    reason = "the thread paint takes the request facts, fetched context and paging state"
)]
pub(crate) fn render_thread_page_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    status: &nodus_client_core::model::Status,
    context: &nodus_client_core::model::Context,
    context_next: Option<&str>,
    backfill_pending: bool,
    style: Option<&SessionStyle>,
) -> String {
    let mut status = status.clone();
    nodus_ui::html::sanitize_status(&mut status);
    let mut context = context.clone();
    for ancestor in &mut context.ancestors {
        nodus_ui::html::sanitize_status(ancestor);
    }
    for descendant in &mut context.descendants {
        nodus_ui::html::sanitize_status(descendant);
    }
    render_thread_for_reader(
        assets,
        staff,
        reader,
        &status,
        &context,
        style,
        None,
        context_next,
        backfill_pending,
    )
}

/// The signed-in thread paint with an explicit Nodus host for a test.
#[cfg(test)]
fn render_thread_for_web(
    assets: &document::Assets,
    web_host: Option<&str>,
    acct: &str,
    staff: bool,
    status: &nodus_client_core::model::Status,
    context: &nodus_client_core::model::Context,
    style: Option<&SessionStyle>,
) -> String {
    let reader = document::Reader::of_handle(acct);
    render_thread_for_reader(
        assets, staff, &reader, status, context, style, web_host, None, false,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "the thread paint takes the request facts, fetched context and paging state"
)]
fn render_thread_for_reader(
    assets: &document::Assets,
    staff: bool,
    reader: &document::Reader,
    status: &nodus_client_core::model::Status,
    context: &nodus_client_core::model::Context,
    style: Option<&SessionStyle>,
    web_host: Option<&str>,
    context_next: Option<&str>,
    backfill_pending: bool,
) -> String {
    let web_host = web_host.map(str::to_owned).or_else(document::instance_host);
    let hosts = document::link_hosts_for(web_host.as_deref(), Some(reader), None);
    let path = hosts.status_path(&status.account.acct, &status.id, status.url.as_deref());
    let reader = reader.clone();
    // The authenticated page is painted for this reader: a sessionless runtime would make
    // the thread screen fall back to the host form and omit `#reply` entirely.
    let runtime = StaticRuntime::thread_for(&reader, status.clone(), context.clone());
    let card = thread_card(status.id.clone());
    let inner = if web_host.is_none() {
        painted_shell(&reader, || {
            nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
                runtime,
                route: Route::Thread {
                    host: String::new(),
                    id: status.id.clone(),
                },
                card: card.clone(),
                header: None,
                banner: None,
            })
        })
    } else {
        use leptos::prelude::RenderHtml as _;

        crate::prepare_render();
        document::with_serves_for_web(web_host.as_deref(), Some(&reader), |_| {
            nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
                runtime,
                route: Route::Thread {
                    host: String::new(),
                    id: status.id.clone(),
                },
                card: card.clone(),
                header: None,
                banner: None,
            })
            .to_html()
        })
    };
    let island = serde_json::json!({
        "kind": "thread",
        "status": status,
        "context": context,
        "context_next": context_next,
        "backfill_pending": backfill_pending,
    });
    document::page_of_with_style(
        assets,
        &reader,
        staff,
        &path,
        "Thread",
        &inner,
        Some(island.to_string()),
        style,
    )
}

/// A remote thread rendered inside the signed-in shell so navigation never flashes empty chrome.
#[expect(
    clippy::too_many_arguments,
    reason = "remote thread SSR takes request facts, target route, fetched status/context, and style"
)]
pub(crate) fn render_signed_in_remote_thread(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    host: &str,
    route_id: &str,
    status: &nodus_client_core::model::Status,
    context: &nodus_client_core::model::Context,
    context_next: Option<&str>,
    backfill_pending: bool,
    style: Option<&SessionStyle>,
) -> String {
    let mut status = status.clone();
    let mut context = context.clone();
    nodus_ui::html::sanitize_status(&mut status);
    for ancestor in &mut context.ancestors {
        nodus_ui::html::sanitize_status(ancestor);
    }
    for descendant in &mut context.descendants {
        nodus_ui::html::sanitize_status(descendant);
    }
    let web_host = document::instance_host();
    let hosts = document::link_hosts_for(web_host.as_deref(), Some(reader), Some(host));
    let path = hosts.status_path(&status.account.acct, route_id, status.url.as_deref());
    let island = serde_json::json!({
        "kind": "thread",
        "host": host,
        "route_id": route_id,
        "status": &status,
        "context": &context,
        "context_next": context_next,
        "backfill_pending": backfill_pending,
    });
    let reader_owned = reader.clone();
    let card = thread_card(status.id.clone());
    let runtime = StaticRuntime::thread_for(&reader_owned, status, context);
    let inner = painted_shell(&reader_owned, || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime,
            route: Route::Thread {
                host: host.to_owned(),
                id: route_id.to_owned(),
            },
            card,
            header: None,
            banner: None,
        })
    });
    document::page_of_with_style(
        assets,
        &reader_owned,
        staff,
        &path,
        "Thread",
        &inner,
        Some(island.to_string()),
        style,
    )
}

/// A remote profile rendered inside the signed-in shell with a `public_account` island.
#[expect(
    clippy::too_many_arguments,
    reason = "remote profile SSR takes request facts, target route, fetched account/statuses, and style"
)]
pub(crate) fn render_signed_in_remote_account(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    host: &str,
    segment: &str,
    tab: nodus_web::shared::router::ProfileTab,
    account: &nodus_client_core::model::Account,
    statuses: &[nodus_client_core::model::Status],
    pinned_statuses: Option<&[nodus_client_core::model::Status]>,
    cursor: Option<&str>,
    backfill_pending: bool,
    style: Option<&SessionStyle>,
) -> String {
    let mut account = account.clone();
    nodus_ui::html::sanitize_account(&mut account);
    let sanitized = |items: &[nodus_client_core::model::Status]| {
        items
            .iter()
            .cloned()
            .map(|mut status| {
                nodus_ui::html::sanitize_status(&mut status);
                status
            })
            .collect::<Vec<_>>()
    };
    let statuses = sanitized(statuses);
    let pinned_statuses = pinned_statuses.map(sanitized);
    let path = format!("/accounts/{host}/{segment}{}", tab.suffix());
    let title = format!("{} · {}", account.acct, reader.acct);
    let route = if tab == nodus_web::shared::router::ProfileTab::Posts {
        Route::Account(format!("{host}/{segment}"))
    } else {
        Route::AccountTab {
            id: format!("{host}/{segment}"),
            tab,
        }
    };
    let island = serde_json::json!({
        "kind": "public_account",
        "host": host,
        "segment": segment,
        "tab": profile_tab_name(tab),
        "account": &account,
        "statuses": &statuses,
        "pinned_statuses": &pinned_statuses,
        "cursor": cursor,
        "backfill_pending": backfill_pending,
    });
    let image_preloads = profile_image_preloads(&account);
    let reader_owned = reader.clone();
    let runtime = StaticRuntime::profile_for(
        &reader_owned,
        account,
        None,
        statuses,
        cursor.map(std::borrow::ToOwned::to_owned),
        pinned_statuses,
        backfill_pending,
    );
    let inner = painted_shell(&reader_owned, || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime,
            route,
            card: card(),
            header: None,
            banner: None,
        })
    });
    document::page_of_with_style_preloads(
        assets,
        &reader_owned,
        staff,
        &path,
        &title,
        &inner,
        Some(island.to_string()),
        style,
        &image_preloads,
    )
}

/// `/lists`, painted from the shared shell tree.
///
/// Split out of [`read_page_with_style`] so a render test can pin the document this route
/// produces without a network instance: the arm above only supplies the fetched lists and
/// the switch answer.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched lists, style, and switch"
)]
pub fn render_lists_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    title: &str,
    items: Vec<nodus_client_core::model::List>,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    let (staff, notices) = document::shell_answers(reader, staff);
    let seed = nodus_shell::ShellSeed {
        signed_in: true,
        path: path.to_owned(),
        profile: Some(reader.card()),
        style: style.cloned(),
        staff,
        notices,
        ..nodus_shell::ShellSeed::default()
    };
    let runtime = StaticRuntime::lists_for(reader, items.clone());
    let body = painted_shell(reader, || {
        nodus_shell::ShellPage(nodus_shell::ShellPageProps {
            seed: seed.clone(),
            runtime,
            route: leptos::prelude::Signal::stored(Route::Lists),
            card: card(),
            header: None,
            on_home: None,
            staff: None,
            notices: None,
            // The host has no navigation to answer: the paint is the only screen.
            screen: None,
            // No transport, so no published banners: the browser adds them after its read.
            published: None,
            signed_in: None,
            path: None,
            sidebar: None,
            style: None,
            profile: None,
            editor: None,
            on_save: None,
            on_cancel: None,
            on_pick: None,
            notice: None,
        })
    });
    document::page_of_shell(
        assets,
        reader,
        title,
        &body,
        Some(serde_json::json!({ "kind": "lists", "items": items, "cursor": null }).to_string()),
        style,
        &seed,
        hydrated,
    )
}

#[allow(dead_code)]
pub(crate) async fn read_page(
    client: &Client,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    query: Option<&str>,
) -> Option<String> {
    read_page_with_style(client, assets, reader, staff, path, query, None).await
}

pub(crate) async fn read_page_with_style(
    client: &Client,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    query: Option<&str>,
    style: Option<&SessionStyle>,
) -> Option<String> {
    let Some(screen) = Screen::of_path(path) else {
        return read_entity(client, assets, reader, staff, path, style).await;
    };

    let page = match screen.kind {
        ScreenKind::More => None,
        ScreenKind::Notifications => client
            .notifications(PAGE)
            .await
            .map(|(items, cursor)| {
                render_notifications_with_style(
                    assets,
                    reader,
                    staff,
                    path,
                    screen.title,
                    items,
                    cursor,
                    style,
                    document::hydrating(),
                )
            })
            .ok(),
        ScreenKind::Messages => client
            .conversations(PAGE)
            .await
            .map(|(items, cursor)| {
                render_conversations_with_style(
                    assets,
                    reader,
                    staff,
                    path,
                    screen.title,
                    items,
                    cursor,
                    style,
                    document::hydrating(),
                )
            })
            .ok(),
        ScreenKind::Saved { bookmarks } => {
            read_saved(
                client,
                assets,
                reader,
                staff,
                path,
                bookmarks,
                style,
                document::hydrating(),
            )
            .await
        }
        // The one screen whose whole tree is painted by `nodus-shell`, so the browser can
        // adopt it instead of swapping the paint out. The seed is the data the document
        // already knows; the client reads the same seed back and draws the same frame.
        ScreenKind::Lists => client
            .lists()
            .await
            .map(|items| {
                render_lists_with_style(
                    assets,
                    reader,
                    staff,
                    path,
                    screen.title,
                    items,
                    style,
                    document::hydrating(),
                )
            })
            .ok(),
        ScreenKind::Scheduled => client
            .scheduled()
            .await
            .map(|items| {
                render_scheduled_with_style(
                    assets,
                    reader,
                    staff,
                    path,
                    screen.title,
                    items,
                    style,
                    document::hydrating(),
                )
            })
            .ok(),
        ScreenKind::Directory => client
            .directory(true)
            .await
            .map(|items| {
                render_directory_with_style(
                    assets,
                    reader,
                    staff,
                    path,
                    screen.title,
                    items,
                    style,
                    document::hydrating(),
                )
            })
            .ok(),
        ScreenKind::Search => read_search(client, assets, reader, staff, path, query, style).await,
        ScreenKind::Settings => Some(render_unclaimed_with_style(
            assets, reader, staff, path, style,
        )),
        _ => None,
    };
    if page.is_some() {
        return page;
    }
    read_entity(client, assets, reader, staff, path, style).await
}

/// Before the routes with a name in them: one account, or one thread.
/// A profile page, painted by the shared renderer with the account's public metadata
/// fields for every reader, owner or visitor.
#[cfg(test)]
#[must_use]
pub fn render_account(
    assets: &document::Assets,
    acct: &str,
    staff: bool,
    account: &nodus_client_core::model::Account,
    statuses: &[nodus_client_core::model::Status],
    cursor: Option<&str>,
) -> String {
    render_account_with_style(
        assets,
        &document::Reader::of_handle(acct),
        staff,
        account,
        None,
        statuses,
        cursor,
        None,
    )
}

#[cfg(test)]
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "one account renderer needs the request facts, profile data, style, and cursor"
)]
pub fn render_account_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    account: &nodus_client_core::model::Account,
    relationship: Option<&nodus_client_core::model::Relationship>,
    statuses: &[nodus_client_core::model::Status],
    cursor: Option<&str>,
    style: Option<&SessionStyle>,
) -> String {
    render_account_page_with_style(
        assets,
        reader,
        staff,
        account,
        relationship,
        statuses,
        None,
        cursor,
        false,
        ProfileTab::Posts,
        style,
    )
}

/// A profile page carrying whether the origin still has background posts queued.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "the profile paint takes the request facts, fetched page, cursor and pending state"
)]
pub(crate) fn render_account_page_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    account: &nodus_client_core::model::Account,
    relationship: Option<&nodus_client_core::model::Relationship>,
    statuses: &[nodus_client_core::model::Status],
    pinned_statuses: Option<&[nodus_client_core::model::Status]>,
    cursor: Option<&str>,
    backfill_pending: bool,
    tab: ProfileTab,
    style: Option<&SessionStyle>,
) -> String {
    let mut account = account.clone();
    nodus_ui::html::sanitize_account(&mut account);
    let sanitized = |items: &[nodus_client_core::model::Status]| {
        items
            .iter()
            .cloned()
            .map(|mut status| {
                nodus_ui::html::sanitize_status(&mut status);
                status
            })
            .collect::<Vec<_>>()
    };
    let statuses = sanitized(statuses);
    let pinned_statuses = pinned_statuses.map(sanitized);
    let path = format!("/accounts/{}{}", account.id, tab.suffix());
    let title = format!("{} · {}", account.acct, reader.acct);
    let route = if tab == ProfileTab::Posts {
        Route::Account(account.id.clone())
    } else {
        Route::AccountTab {
            id: account.id.clone(),
            tab,
        }
    };
    // The account screen asks the runtime who is signed in to tell the reader's own profile
    // from somebody else's, so the paint carries the session's own account id.
    let runtime = StaticRuntime::profile_for(
        reader,
        account.clone(),
        relationship.cloned(),
        statuses.clone(),
        cursor.map(std::borrow::ToOwned::to_owned),
        pinned_statuses.clone(),
        backfill_pending,
    );
    let painted = painted_shell(reader, || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime,
            route,
            card: card(),
            header: None,
            banner: None,
        })
    });
    let island = serde_json::json!({
        "kind": "account",
        "tab": profile_tab_name(tab),
        "account": account,
        "relationship": relationship,
        "statuses": statuses,
        "pinned_statuses": pinned_statuses,
        "cursor": cursor,
        "backfill_pending": backfill_pending,
    });
    let image_preloads = profile_image_preloads(&account);
    document::page_of_with_style_preloads(
        assets,
        reader,
        staff,
        &path,
        &title,
        &painted,
        Some(island.to_string()),
        style,
        &image_preloads,
    )
}

#[cfg(test)]
fn render_notifications(
    assets: &document::Assets,
    acct: &str,
    staff: bool,
    path: &str,
    title: &str,
    items: Vec<nodus_client_core::model::Notification>,
    cursor: Option<String>,
) -> String {
    render_notifications_with_style(
        assets,
        &document::Reader::of_handle(acct),
        staff,
        path,
        title,
        items,
        cursor,
        None,
        false,
    )
}

/// `/notifications`, painted from the shared shell tree.
///
/// Same shape as [`render_lists_with_style`]: the switch decides only whether the document
/// advertises adoption, never what is painted. The status cards are the client's own view
/// so the author menu and the share button are in the tree the browser adopts, and the
/// page's `PageHeader` is drawn by the screen rather than passed in as `header`.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched notifications, style, and switch"
)]
fn render_notifications_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    title: &str,
    mut items: Vec<nodus_client_core::model::Notification>,
    cursor: Option<String>,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    for item in &mut items {
        nodus_ui::html::sanitize_notification(item);
    }
    let (staff, notices) = document::shell_answers(reader, staff);
    let seed = nodus_shell::ShellSeed {
        signed_in: true,
        path: path.to_owned(),
        profile: Some(reader.card()),
        style: style.cloned(),
        staff,
        notices,
        ..nodus_shell::ShellSeed::default()
    };
    let runtime = StaticRuntime::pages_for(
        reader,
        [(
            PageKind::Notifications,
            PageEntry {
                items: PageItems::Notifications(items.clone()),
                cursor: cursor.clone(),
                fetched_at: None,
            },
        )],
    );
    let viewer = reader.account_id.clone();
    let body = painted_shell(reader, || {
        let card: nodus_ui::components::card_renderer::CardRenderer =
            Arc::new(move |status, gallery| {
                crate::rows::status_card_view(&status, Some(&viewer), gallery)
            });
        nodus_shell::ShellPage(nodus_shell::ShellPageProps {
            seed: seed.clone(),
            runtime,
            route: leptos::prelude::Signal::stored(Route::Notifications),
            card,
            // The screen draws its own `PageHeader`; shared chrome would name it twice.
            header: None,
            on_home: None,
            staff: None,
            notices: None,
            // The host has no navigation to answer: the paint is the only screen.
            screen: None,
            // No transport, so no published banners: the browser adds them after its read.
            published: None,
            signed_in: None,
            path: None,
            sidebar: None,
            style: None,
            profile: None,
            editor: None,
            on_save: None,
            on_cancel: None,
            on_pick: None,
            notice: None,
        })
    });
    document::page_of_shell(
        assets,
        reader,
        title,
        &body,
        Some(
            serde_json::json!({ "kind": "notifications", "items": items, "cursor": cursor })
                .to_string(),
        ),
        style,
        &seed,
        hydrated,
    )
}

/// `/messages`, painted from the shared shell tree.
///
/// The conversation rows carry only data the paint can know: the preview text, the unread
/// state and the relative age. `muted` starts empty on both sides because it is a browser
/// read; the row shape itself is the client's own.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched conversations, style, and switch"
)]
fn render_conversations_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    title: &str,
    mut items: Vec<nodus_client_core::model::Conversation>,
    cursor: Option<String>,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    for item in &mut items {
        nodus_ui::html::sanitize_conversation(item);
    }
    let island = serde_json::json!({
        "kind": "conversations",
        "items": items,
        "cursor": cursor,
    });
    render_shell_pages_with_style(
        assets,
        reader,
        staff,
        path,
        title,
        Route::Messages,
        PageKind::Conversations,
        PageEntry {
            items: PageItems::Conversations(items),
            cursor,
            fetched_at: None,
        },
        island,
        style,
        hydrated,
    )
}

/// `/scheduled`, painted from the shared shell tree.
///
/// The age is the one datum that differs between paint and mount: the rows carry the
/// created timestamp and the client recomputes the age against its own clock. That is a
/// text node, so adoption compares the row structure, not the minute.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched posts, style, and switch"
)]
pub fn render_scheduled_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    title: &str,
    items: Vec<nodus_client_core::model::ScheduledStatus>,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    render_shell_pages_with_style(
        assets,
        reader,
        staff,
        path,
        title,
        Route::Scheduled,
        PageKind::Scheduled,
        PageEntry {
            items: PageItems::Scheduled(items.clone()),
            cursor: None,
            fetched_at: None,
        },
        serde_json::json!({ "kind": "scheduled", "items": items, "cursor": null }),
        style,
        hydrated,
    )
}

/// `/directory`, painted from the shared shell tree.
///
/// The local scope is the one the reader without a scope control sees: `DirectoryScreen`
/// starts `local_only` at `true` and derives its page from the same key, so the paint seeds
/// the local page and the client's first render asks for exactly that page.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched accounts, style, and switch"
)]
pub fn render_directory_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    title: &str,
    mut items: Vec<nodus_client_core::model::Account>,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    for account in &mut items {
        nodus_ui::html::sanitize_account(account);
    }
    render_shell_pages_with_style(
        assets,
        reader,
        staff,
        path,
        title,
        Route::Directory,
        PageKind::Directory(true),
        PageEntry {
            items: PageItems::Accounts(items.clone()),
            cursor: None,
            fetched_at: None,
        },
        serde_json::json!({ "kind": "directory", "items": items, "cursor": null }),
        style,
        hydrated,
    )
}

/// The reads the entity routes make.
///
/// `Client` is the one production implementation; tests supply a fake that counts calls,
/// which is how "one request per page" is asserted instead of described.
#[allow(
    async_fn_in_trait,
    reason = "the trait is private to this module and used only as a generic bound"
)]
pub(crate) trait EntityReads {
    async fn search(&self, query: &str) -> Result<nodus_client_core::model::SearchResults, String>;
    async fn account(&self, id: &str) -> Result<nodus_client_core::model::Account, String>;
    async fn account_statuses(
        &self,
        id: &str,
        limit: u16,
        filter: ProfilePostFilter,
    ) -> Result<(Vec<nodus_client_core::model::Status>, Option<String>), String>;
    async fn account_statuses_pinned(
        &self,
        id: &str,
        limit: u16,
    ) -> Result<(Vec<nodus_client_core::model::Status>, Option<String>), String>;
    async fn status(&self, id: &str) -> Result<nodus_client_core::model::Status, String>;
    async fn context(&self, id: &str) -> Result<nodus_client_core::model::Context, String>;
    async fn profile_page(
        &self,
        id: &str,
        limit: u16,
        filter: ProfilePostFilter,
    ) -> Result<ProfilePage, String>;
    async fn profile_page_pinned(&self, id: &str, limit: u16) -> Result<ProfilePage, String>;
    async fn profile_page_by_handle(
        &self,
        handle: &str,
        limit: u16,
        filter: ProfilePostFilter,
    ) -> Result<ProfilePage, String>;
    async fn profile_page_by_handle_pinned(
        &self,
        handle: &str,
        limit: u16,
    ) -> Result<ProfilePage, String>;
    async fn status_page(&self, id: &str) -> Result<StatusPage, String>;
}

impl EntityReads for Client {
    async fn search(&self, query: &str) -> Result<nodus_client_core::model::SearchResults, String> {
        Client::search(self, query).await
    }

    async fn account(&self, id: &str) -> Result<nodus_client_core::model::Account, String> {
        Client::account(self, id).await
    }

    async fn account_statuses(
        &self,
        id: &str,
        limit: u16,
        filter: ProfilePostFilter,
    ) -> Result<(Vec<nodus_client_core::model::Status>, Option<String>), String> {
        Client::account_statuses(self, id, limit, filter).await
    }

    async fn account_statuses_pinned(
        &self,
        id: &str,
        limit: u16,
    ) -> Result<(Vec<nodus_client_core::model::Status>, Option<String>), String> {
        Client::account_statuses_pinned(self, id, limit).await
    }

    async fn status(&self, id: &str) -> Result<nodus_client_core::model::Status, String> {
        Client::status(self, id).await
    }

    async fn context(&self, id: &str) -> Result<nodus_client_core::model::Context, String> {
        Client::context(self, id).await
    }

    async fn profile_page(
        &self,
        id: &str,
        limit: u16,
        filter: ProfilePostFilter,
    ) -> Result<ProfilePage, String> {
        Client::profile_page(self, id, limit, filter).await
    }

    async fn profile_page_pinned(&self, id: &str, limit: u16) -> Result<ProfilePage, String> {
        Client::profile_page_pinned(self, id, limit).await
    }

    async fn profile_page_by_handle(
        &self,
        handle: &str,
        limit: u16,
        filter: ProfilePostFilter,
    ) -> Result<ProfilePage, String> {
        Client::profile_page_by_handle(self, handle, limit, filter).await
    }

    async fn profile_page_by_handle_pinned(
        &self,
        handle: &str,
        limit: u16,
    ) -> Result<ProfilePage, String> {
        Client::profile_page_by_handle_pinned(self, handle, limit).await
    }

    async fn status_page(&self, id: &str) -> Result<StatusPage, String> {
        Client::status_page(self, id).await
    }
}

pub(crate) async fn read_entity(
    client: &Client,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    style: Option<&SessionStyle>,
) -> Option<String> {
    read_entity_with(client, assets, reader, staff, path, style).await
}

/// A host without its port, so two spellings of one instance compare equal.
///
/// A session records the instance as the normalized `host:port` it signed in on, while
/// the account's `acct` and some addresses carry the same host without the port. The port
/// is not part of which instance owns the account.
fn without_port(host: &str) -> &str {
    let host = host.trim();
    match host.rsplit_once(':') {
        Some((name, port))
            if !name.is_empty()
                && !name.contains(':')
                && !port.is_empty()
                && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            name
        }
        _ => host,
    }
}

/// One account or one thread, read once when the instance hydrates pages itself.
///
/// The client is generic over [`EntityReads`] so a test can inject a fake transport and
/// count the requests a render makes. `pages` is asked once here, from the answer
/// `capabilities::resolve` already cached for this host.
async fn read_entity_with<R: EntityReads>(
    reads: &R,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    style: Option<&SessionStyle>,
) -> Option<String> {
    // A remote-qualified session acct names the instance that knows the account; a bare
    // Mastodon acct has no `@host`, so the session's own host — which the reader carries —
    // is the one whose pages endpoints answer. Reading the host out of a bare handle would
    // gate every local reader out of the pages endpoints.
    let instance_host = reader
        .acct
        .split_once('@')
        .map_or(reader.host.as_str(), |(_, host)| host);
    let pages = crate::capabilities::serves_pages(instance_host);
    if let Some(rest) = path.strip_prefix("/accounts/") {
        if rest.is_empty() {
            return None;
        }
        // `/accounts/{host}/{name|id}` is the permanent address; `/accounts/{id}` is the
        // older one. The host has to be the reader's own instance, because `reads` speaks
        // for the session: another instance's profile is a public read, not this page.
        let (host, segment, tab) = parse_account_profile_path(rest)?;
        if let Some(host) = host
            && !without_port(host).eq_ignore_ascii_case(without_port(instance_host))
        {
            return None;
        }
        let filter = profile_tab_filter(tab);
        let by_id = crate::public_api::looks_like_id(segment);
        if pages {
            // A handle is resolved by the instance inside the page read itself, so the
            // name never costs a second round trip. The id form is unchanged.
            let reference = if by_id {
                segment.to_owned()
            } else {
                format!("{segment}@{instance_host}")
            };
            let page_fut = async {
                if by_id {
                    reads.profile_page(segment, PAGE, filter).await
                } else {
                    reads.profile_page_by_handle(&reference, PAGE, filter).await
                }
            };
            let pinned_fut = async {
                if tab == ProfileTab::Posts {
                    let pinned = if by_id {
                        reads.profile_page_pinned(segment, PAGE).await
                    } else {
                        reads.profile_page_by_handle_pinned(&reference, PAGE).await
                    };
                    pinned.ok().map(|page| page.statuses)
                } else {
                    None
                }
            };
            let (page, pinned_statuses) = tokio::join!(page_fut, pinned_fut);
            let page = page.ok()?;
            return Some(render_account_page_with_style(
                assets,
                reader,
                staff,
                &page.account,
                page.relationship.as_ref(),
                &page.statuses,
                pinned_statuses.as_deref(),
                page.page.next.as_deref(),
                page.backfill_pending,
                tab,
                style,
            ));
        }
        // The pre-`pages` adapter still needs the id: it has no read that takes a handle.
        let id = if by_id {
            segment.to_owned()
        } else {
            let wanted = segment.to_owned();
            reads
                .search(&format!("@{segment}@{instance_host}"))
                .await
                .ok()?
                .accounts
                .into_iter()
                .find(|account| {
                    let (name, host) = match account.acct.split_once('@') {
                        Some((name, host)) => (name, host),
                        None => (account.acct.as_str(), instance_host),
                    };
                    name.eq_ignore_ascii_case(&wanted) && host.eq_ignore_ascii_case(instance_host)
                })?
                .id
        };
        return read_entity_pre_pages(
            reads,
            assets,
            reader,
            staff,
            PrePages::Account { id: &id, tab },
            style,
        )
        .await;
    }
    let id = path.strip_prefix("/status/")?;
    if id.is_empty() || id.contains('/') {
        return None;
    }
    if pages {
        let page = reads.status_page(id).await.ok()?;
        let context = nodus_client_core::model::Context {
            ancestors: page.ancestors,
            descendants: page.descendants,
        };
        return Some(render_thread_page_with_style(
            assets,
            reader,
            staff,
            &page.status,
            &context,
            page.context.next.as_deref(),
            page.backfill_pending,
            style,
        ));
    }
    read_entity_pre_pages(reads, assets, reader, staff, PrePages::Status(id), style).await
}

/// Splits `/accounts/{rest}` into its optional host, account segment, and profile tab.
///
/// `/accounts/{id}/{tab}` and `/accounts/{host}/{name}/{tab}` carry the tab as a trailing
/// segment; `/accounts/{host}/{name}` keeps both segments as host and handle even when the
/// handle happens to spell a tab name.
fn parse_account_profile_path(rest: &str) -> Option<(Option<&str>, &str, ProfileTab)> {
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() {
        return None;
    }
    let mut segments = rest.split('/');
    let first = segments.next()?;
    if first.is_empty() {
        return None;
    }
    let second = segments.next();
    let third = segments.next();
    if segments.next().is_some() {
        return None;
    }
    match (second, third) {
        (None, _) => Some((None, first, ProfileTab::Posts)),
        (Some(second), None) => {
            if let Some(tab) = ProfileTab::from_segment(second) {
                if crate::public_api::looks_like_id(first) {
                    return Some((None, first, tab));
                }
            }
            Some((Some(first), second, ProfileTab::Posts))
        }
        (Some(second), Some(third)) => {
            let tab = ProfileTab::from_segment(third)?;
            Some((Some(first), second, tab))
        }
    }
}

/// The post filter a profile tab asks the instance for (`only_media` on Media).
pub(crate) fn profile_tab_filter(tab: ProfileTab) -> ProfilePostFilter {
    match tab {
        ProfileTab::Media => ProfilePostFilter::MediaOnly,
        _ => ProfilePostFilter::All,
    }
}

/// The lowercase tab discriminator emitted in `#nodus-page` account islands.
fn profile_tab_name(tab: ProfileTab) -> &'static str {
    match tab {
        ProfileTab::Posts => "posts",
        ProfileTab::Media => "media",
        ProfileTab::Followers => "followers",
        ProfileTab::Following => "following",
    }
}

/// Which entity an instance without `pages` has to assemble.
enum PrePages<'a> {
    Account { id: &'a str, tab: ProfileTab },
    Status(&'a str),
}

/// The pre-`pages` path: today's reads, kept for Mastodon, Misskey and older nodus.
///
/// This is the one adapter for instances that do not advertise `pages`; it is the only
/// place that assembles a profile or a thread out of more than one call. Do not grow it
/// into a second hydrator.
async fn read_entity_pre_pages<R: EntityReads>(
    reads: &R,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    entity: PrePages<'_>,
    style: Option<&SessionStyle>,
) -> Option<String> {
    match entity {
        PrePages::Account { id, tab } => {
            let filter = profile_tab_filter(tab);
            let (account, statuses, pinned_statuses) = tokio::join!(
                reads.account(id),
                reads.account_statuses(id, PAGE, filter),
                async {
                    if tab == ProfileTab::Posts {
                        reads
                            .account_statuses_pinned(id, PAGE)
                            .await
                            .ok()
                            .map(|(items, _)| items)
                    } else {
                        None
                    }
                }
            );
            let account = account.ok()?;
            let (statuses, cursor) = statuses.ok()?;
            Some(render_account_page_with_style(
                assets,
                reader,
                staff,
                &account,
                None,
                &statuses,
                pinned_statuses.as_deref(),
                cursor.as_deref(),
                false,
                tab,
                style,
            ))
        }
        PrePages::Status(id) => {
            let status = reads.status(id).await.ok()?;
            let context = reads.context(id).await.ok()?;
            Some(document::thread_page_with_style(
                assets, reader, staff, &status, &context, style,
            ))
        }
    }
}

/// Favourites or bookmarks: one screen, two shelves, the same shape.
#[expect(
    clippy::too_many_arguments,
    reason = "the read needs the request facts and the arm's switch answer"
)]
pub(crate) async fn read_saved(
    client: &Client,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    bookmarks: bool,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> Option<String> {
    let (statuses, cursor) = client.saved(bookmarks, PAGE).await.ok()?;
    Some(render_saved_with_style(
        assets, reader, staff, path, bookmarks, statuses, cursor, style, hydrated,
    ))
}

/// `/saved/favourites` and `/saved/bookmarks`: one screen, two shelves, the same shell.
#[expect(
    clippy::too_many_arguments,
    reason = "one route renderer needs the request facts, fetched statuses, style, and switch"
)]
pub fn render_saved_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    bookmarks: bool,
    mut statuses: Vec<nodus_client_core::model::Status>,
    cursor: Option<String>,
    style: Option<&SessionStyle>,
    hydrated: bool,
) -> String {
    use nodus_pages::pages::saved::shelf::Shelf;

    for status in &mut statuses {
        nodus_ui::html::sanitize_status(status);
    }
    let shelf = if bookmarks {
        Shelf::Bookmarks
    } else {
        Shelf::Favourites
    };
    let kind = if bookmarks {
        PageKind::Bookmarks
    } else {
        PageKind::Favourites
    };
    render_shell_pages_with_style(
        assets,
        reader,
        staff,
        path,
        shelf.label(),
        Route::Saved(shelf.slug().to_owned()),
        kind,
        PageEntry {
            items: PageItems::Statuses(statuses.clone()),
            cursor: cursor.clone(),
            fetched_at: None,
        },
        serde_json::json!({
            "kind": if bookmarks { "bookmarks" } else { "favourites" },
            "items": statuses,
            "cursor": cursor,
        }),
        style,
        hydrated,
    )
}

/// The search page, the one route whose argument comes from the query string.
///
/// It stays hand-painted: `Route::from_path` sees only the path, so the client's route
/// carries no query and would draw a different screen than the paint. Adoption waits for a
/// route that carries the query itself.
pub(crate) async fn read_search(
    client: &Client,
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    query: Option<&str>,
    style: Option<&SessionStyle>,
) -> Option<String> {
    let query = query
        .and_then(|query| {
            query.split('&').find_map(|pair| {
                let (name, value) = pair.split_once('=')?;
                (name == "q").then(|| percent_decode(value))
            })
        })
        .unwrap_or_default();
    if query.trim().is_empty() {
        return None;
    }
    let mut results = client.search(&query).await.ok()?;
    Some(render_search_with_style(
        assets,
        reader,
        staff,
        path,
        &query,
        &mut results,
        style,
    ))
}

/// A search answer, painted from the shared route view.
///
/// Split out of [`read_search`] so a render test can pin the document without a network
/// instance. The paint carries the reader's capability answer, so a surface the instance
/// refuses is drawn as the refusal the browser's own frame would draw.
pub(crate) fn render_search_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    query: &str,
    results: &mut nodus_client_core::model::SearchResults,
    style: Option<&SessionStyle>,
) -> String {
    nodus_ui::html::sanitize_search_results(results);
    let runtime = StaticRuntime::pages_with_query_for(
        reader,
        [(
            PageKind::Search(query.to_owned()),
            PageEntry {
                items: PageItems::Search(Box::new(results.clone())),
                cursor: None,
                fetched_at: None,
            },
        )],
        [("q".to_owned(), query.to_owned())],
    );
    let inner = painted_shell(reader, || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime,
            route: Route::Search,
            card: card(),
            header: None,
            banner: None,
        })
    });
    let island = serde_json::json!({
        "kind": "search",
        "query": query,
        "items": results,
        "cursor": null,
    })
    .to_string();
    document::page_of_with_style(
        assets,
        reader,
        staff,
        path,
        "Search",
        &inner,
        Some(island),
        style,
    )
}

/// Percent-decoding for the one query parameter this host reads. `+` is a space because a
/// search box is what sends it.
pub(crate) fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
                if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    decoded.push(byte);
                    index += 3;
                } else {
                    decoded.push(bytes[index]);
                    index += 1;
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// An anonymous shared link: the post and its thread, read without a session.
#[cfg(test)]
pub fn render_public_thread(
    assets: &document::Assets,
    host: &str,
    id: &str,
    status: nodus_client_core::model::Status,
    context: nodus_client_core::model::Context,
) -> String {
    render_public_thread_with_web(
        assets,
        document::instance_host().as_deref(),
        host,
        id,
        status,
        context,
    )
}

/// The public thread paint with an explicit Nodus host for a test.
#[cfg(test)]
pub(crate) fn render_public_thread_with_web(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    status: nodus_client_core::model::Status,
    context: nodus_client_core::model::Context,
) -> String {
    render_public_thread_with_options(
        assets, web_host, host, id, status, context, false, false, None,
    )
}

/// The public thread paint; `show_sensitive` lets an explicit share link advertise a
/// sensitive post's text and media to link unfurlers, while `discord_embed` keeps
/// Discord-only component payloads off every other unfurler (including Telegram).
#[expect(
    clippy::too_many_arguments,
    reason = "one public thread paint needs the request facts, status/context, sensitivity and preview translation"
)]
#[cfg(test)]
pub(crate) fn render_public_thread_with_options(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    status: nodus_client_core::model::Status,
    context: nodus_client_core::model::Context,
    show_sensitive: bool,
    discord_embed: bool,
    discord_translation: Option<&DiscordTranslation>,
) -> String {
    render_public_thread_inner(
        assets,
        web_host,
        host,
        id,
        status,
        context,
        None,
        false,
        show_sensitive,
        discord_embed,
        discord_translation,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "one public thread paint needs the request facts, paging meta, status/context, sensitivity and preview translation"
)]
pub(crate) fn render_public_thread_with_meta(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    status: nodus_client_core::model::Status,
    context: nodus_client_core::model::Context,
    context_next: Option<&str>,
    backfill_pending: bool,
    show_sensitive: bool,
    discord_embed: bool,
    discord_translation: Option<&DiscordTranslation>,
) -> String {
    render_public_thread_inner(
        assets,
        web_host,
        host,
        id,
        status,
        context,
        context_next,
        backfill_pending,
        show_sensitive,
        discord_embed,
        discord_translation,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "one public thread paint needs the request facts, paging meta, status/context, sensitivity and preview translation"
)]
fn render_public_thread_inner(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    mut status: nodus_client_core::model::Status,
    mut context: nodus_client_core::model::Context,
    context_next: Option<&str>,
    backfill_pending: bool,
    show_sensitive: bool,
    discord_embed: bool,
    discord_translation: Option<&DiscordTranslation>,
) -> String {
    nodus_ui::html::sanitize_status(&mut status);
    for ancestor in &mut context.ancestors {
        nodus_ui::html::sanitize_status(ancestor);
    }
    for descendant in &mut context.descendants {
        nodus_ui::html::sanitize_status(descendant);
    }
    let path = document::link_hosts_for(web_host, None, Some(host)).status_path(
        &status.account.acct,
        id,
        status.url.as_deref(),
    );
    let handle = format!("@{}", status.account.acct.trim_start_matches('@'));
    let author = if status.account.display_name.trim().is_empty() {
        handle.clone()
    } else {
        format!("{} ({handle})", status.account.display_name.trim())
    };
    let summary = plain_summary(&status.content);
    let spoiler = status.spoiler_text.trim();
    let meta_title = if summary.is_empty() {
        format!("Post by {author}")
    } else {
        truncate_summary(&summary, 90)
    };
    let sensitive_hidden = status.sensitive && !show_sensitive;
    let meta_description = if sensitive_hidden {
        if spoiler.is_empty() {
            "Sensitive content".to_owned()
        } else {
            format!("Sensitive content: {spoiler}")
        }
    } else if !summary.is_empty() {
        truncate_summary(&summary, 300)
    } else if !spoiler.is_empty() {
        truncate_summary(spoiler, 300)
    } else {
        format!("Post by {author} on Nodus")
    };
    let meta_images: Vec<String> = if sensitive_hidden {
        Vec::new()
    } else {
        let mut images: Vec<String> = Vec::new();
        for media in &status.media_attachments {
            let raw = match media.kind {
                nodus_client_core::model::MediaKind::Image => {
                    media.url.as_deref().or(media.preview_url.as_deref())
                }
                _ => media.preview_url.as_deref().or(media.url.as_deref()),
            };
            if let Some(url) = raw.and_then(|raw| social_media_url(raw, web_host)) {
                if !images.contains(&url) {
                    images.push(url);
                }
                if images.len() >= 4 {
                    break;
                }
            }
        }
        if images.is_empty() {
            if let Some(url) = social_media_url(&status.account.avatar, web_host) {
                images.push(url);
            }
        }
        images
    };
    let nodus_post_url = web_host
        .map(|h| format!("https://{}{path}", h.trim_end_matches('/')))
        .or_else(|| status.url.clone().filter(|url| !url.trim().is_empty()));
    let meta_url = nodus_post_url.clone();
    let mut gallery_urls: Vec<String> = Vec::new();
    let mut gallery_descriptions: Vec<String> = Vec::new();
    if !sensitive_hidden {
        for media in &status.media_attachments {
            if gallery_urls.len() >= 10 {
                break;
            }
            let url = match media.kind {
                nodus_client_core::model::MediaKind::Image => {
                    media.url.clone().or_else(|| media.preview_url.clone())
                }
                _ => media.preview_url.clone().or_else(|| media.url.clone()),
            };
            if let Some(url) = url.as_deref().and_then(discord_media_url) {
                gallery_urls.push(url.to_owned());
                gallery_descriptions.push(media.description.clone().unwrap_or_default());
            }
        }
        if let Some(quote) = status.quote.as_deref()
            && !quote.sensitive
        {
            for media in &quote.media_attachments {
                if gallery_urls.len() >= 10 {
                    break;
                }
                let url = match media.kind {
                    nodus_client_core::model::MediaKind::Image => {
                        media.url.clone().or_else(|| media.preview_url.clone())
                    }
                    _ => media.preview_url.clone().or_else(|| media.url.clone()),
                };
                if let Some(url) = url.as_deref().and_then(discord_media_url) {
                    gallery_urls.push(url.to_owned());
                    gallery_descriptions.push(media.description.clone().unwrap_or_default());
                }
            }
        }
    }
    let discord_component = if sensitive_hidden || !discord_embed {
        None
    } else {
        discord_post_component(
            &status,
            discord_translation,
            &gallery_urls,
            &gallery_descriptions,
        )
    };
    let meta = document::SocialMeta {
        title: Some(meta_title),
        description: meta_description,
        images: meta_images,
        url: meta_url,
        kind: "article",
        discord_component,
    };
    let island = serde_json::json!({
        "kind": "thread",
        "host": host,
        "route_id": id,
        "status": &status,
        "context": &context,
        "context_next": context_next,
        "backfill_pending": backfill_pending,
    });
    let card = thread_card(status.id.clone());
    let inner = painted_with_web_host(web_host, Some(host), || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime: StaticRuntime::thread(status, context),
            route: Route::Thread {
                host: host.to_owned(),
                id: id.to_owned(),
            },
            card,
            header: None,
            banner: None,
        })
    });
    document::page_of_public_meta_preloads_island(
        assets,
        &path,
        &meta.title.clone().unwrap_or_else(|| "Post".to_owned()),
        &inner,
        false,
        Some(&meta),
        &[],
        Some(island.to_string()),
    )
}

/// Plain text for a social card: tags and entities stripped, whitespace collapsed.
fn plain_summary(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            other if !in_tag => out.push(other),
            _ => {}
        }
    }
    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A card-sized cut of a sentence, on a character boundary and never mid-word when it can
/// be helped.
fn truncate_summary(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max).collect();
    if let Some(space) = cut.rfind(' ') {
        cut.truncate(space);
    }
    cut.push('…');
    cut
}

/// One translation rendered into a Discord link preview.
#[derive(Debug, Clone)]
pub(crate) struct DiscordTranslation {
    /// Sanitised translated HTML, converted to plain text for the embed.
    pub content_html: String,
    /// Language the translation came from (detected or declared).
    pub source: String,
    /// Language the translation went to.
    pub target: String,
    /// Provider name, e.g. `libretranslate`.
    pub provider: String,
}

/// Escapes Discord markdown so a post, name or translation cannot restructure the embed.
///
/// Underscores are left alone: Discord renders them literally in inline text, and a
/// backslash before one leaks through as `\_` for handles such as `Colon_BR`.
fn discord_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if matches!(ch, '\\' | '*' | '`' | '~' | '[' | ']') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// A public absolute https URL an unfurler can fetch for a preview image.
fn valid_https_media_url(raw: &str) -> bool {
    if raw.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str().is_some_and(|host| !host.is_empty())
        && parsed.username().is_empty()
        && parsed.password().is_none()
}

/// A media URL for link unfurlers: absolute https, and routed through this Nodus host's
/// anonymous-aware image proxy when the picture lives on another host.
fn social_media_url(raw: &str, web_host: Option<&str>) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let host = web_host
        .map(|host| host.trim().trim_end_matches('/'))
        .filter(|host| !host.is_empty());
    let Some(host) = host else {
        return valid_https_media_url(raw).then(|| raw.to_owned());
    };
    if raw.starts_with('/') && !raw.starts_with("//") {
        let absolute = format!("https://{host}{raw}");
        return valid_https_media_url(&absolute).then_some(absolute);
    }
    let proxied = nodus_ui::picture::remote_picture_url(raw, Some(host));
    let absolute = if proxied.starts_with('/') {
        format!("https://{host}{proxied}")
    } else {
        proxied
    };
    valid_https_media_url(&absolute).then_some(absolute)
}

/// A plain http(s) URL Discord may fetch for a thumbnail or gallery item.
fn discord_media_url(raw: &str) -> Option<&str> {
    let url = raw.trim();
    (!url.is_empty()
        && url.len() <= 2048
        && (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(|ch| ch.is_whitespace() || ch.is_control()))
    .then_some(url)
}

/// The author line: bold display name over the handle in Discord subtext.
///
/// Discord Components v2 Text Display renders masked Markdown links literally instead
/// of as clickable links, so the line stays plain text and the surrounding Open Graph
/// `og:url`/canonical metadata carries the post address instead.
fn discord_author_line(account: &nodus_client_core::model::Account) -> String {
    let handle_acct = format!("@{}", account.acct.trim_start_matches('@'));
    let handle_clean = handle_acct.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let display = if account.display_name.trim().is_empty() {
        handle_clean.clone()
    } else {
        account
            .display_name
            .trim()
            .replace("\r\n", " ")
            .replace(['\r', '\n'], " ")
    };
    let name = discord_inline(&display);
    let handle = discord_inline(&handle_clean);
    format!("**{name}**\n-# {handle}")
}

/// Prefixes every line of `text` with Discord's blockquote marker.
fn discord_blockquote(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn language_label(code: &str) -> String {
    let primary = code
        .trim()
        .to_ascii_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let name = match primary.as_str() {
        "en" => "English",
        "ja" => "Japanese",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "it" => "Italian",
        "nl" => "Dutch",
        "pl" => "Polish",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "ko" => "Korean",
        "zh" => "Chinese",
        "ar" => "Arabic",
        "am" => "Amharic",
        "tr" => "Turkish",
        "sv" => "Swedish",
        "fi" => "Finnish",
        "da" => "Danish",
        "no" => "Norwegian",
        "cs" => "Czech",
        "el" => "Greek",
        "he" | "iw" => "Hebrew",
        "hi" => "Hindi",
        "id" => "Indonesian",
        "vi" => "Vietnamese",
        "th" => "Thai",
        _ => return code.trim().to_uppercase(),
    };
    name.to_owned()
}

fn provider_label(provider: &str) -> String {
    match provider.trim().to_ascii_lowercase().as_str() {
        "libretranslate" => "LibreTranslate".to_owned(),
        other => other.to_owned(),
    }
}

fn discord_quote_component(
    quote: &nodus_client_core::model::Status,
    quote_max: usize,
) -> serde_json::Value {
    let header = discord_author_line(&quote.account);
    let mut content = header
        .lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    if quote.sensitive {
        content.push_str("\n> -# Sensitive quoted post");
    } else {
        let body = truncate_summary(&discord_inline(&plain_summary(&quote.content)), quote_max);
        if !body.is_empty() {
            content.push_str(&format!("\n> \n> {body}"));
        }
    }
    match discord_media_url(&quote.account.avatar) {
        Some(avatar) => serde_json::json!({
            "type": 9,
            "components": [{"type": 10, "content": content}],
            "accessory": {"type": 11, "media": {"url": avatar}}
        }),
        None => serde_json::json!({"type": 10, "content": content}),
    }
}

/// The Discord component-embed payload for a post.
///
/// Mirrors a FixupX-style preview: author section with avatar and bold name, original
/// text, an optional translation rendered as a blockquote with its source/target/provider
/// line, an optional quoted post (author, avatar and text), and a Media Gallery for up to
/// ten pictures from the post and its quote. The post and profile addresses live in the
/// page's Open Graph metadata because Discord Components v2 Text Display renders masked
/// Markdown links literally instead of as clickable links.
///
/// Discord caps the whole document at 3,000 bytes, so the builder degrades by shrinking
/// the gallery first and then shortening text until it fits; when nothing fits the Open
/// Graph fallback answers.
fn discord_post_component(
    status: &nodus_client_core::model::Status,
    translation: Option<&DiscordTranslation>,
    gallery_urls: &[String],
    descriptions: &[String],
) -> Option<String> {
    let avatar = discord_media_url(&status.account.avatar);
    let author = discord_author_line(&status.account);
    let body_text = plain_summary(&status.content);
    let cw = status.spoiler_text.trim();
    let translation_text = translation.map(|item| plain_summary(&item.content_html));
    let translation_note = translation.map(|item| {
        format!(
            "-# Translated from {} to {} · {}",
            language_label(&item.source),
            language_label(&item.target),
            provider_label(&item.provider)
        )
    });
    let quote = status.quote.as_deref();

    let build = |media_count: usize,
                 body_max: usize,
                 translation_max: usize,
                 quote_max: usize,
                 keep_quote: bool,
                 keep_translation: bool|
     -> Option<String> {
        let mut components: Vec<serde_json::Value> = Vec::new();
        if let Some(avatar) = avatar {
            components.push(serde_json::json!({
                "type": 9,
                "components": [{"type": 10, "content": author}],
                "accessory": {"type": 11, "media": {"url": avatar}}
            }));
        } else {
            components.push(serde_json::json!({"type": 10, "content": author}));
        }

        let mut body = String::new();
        if !cw.is_empty() {
            body.push_str(&format!("-# CW: {}\n", discord_inline(cw)));
        }
        if !body_text.is_empty() {
            body.push_str(&discord_inline(&truncate_summary(&body_text, body_max)));
        }
        if !body.is_empty() {
            components.push(serde_json::json!({"type": 10, "content": body}));
        }

        if keep_translation
            && let (Some(text), Some(note)) =
                (translation_text.as_deref(), translation_note.as_deref())
        {
            let quoted =
                discord_blockquote(&discord_inline(&truncate_summary(text, translation_max)));
            if !quoted.is_empty() {
                components.push(serde_json::json!({
                    "type": 10,
                    "content": format!("{note}\n{quoted}")
                }));
            }
        }

        if keep_quote && let Some(quote) = quote {
            components.push(serde_json::json!({"type": 14, "spacing": 1}));
            components.push(discord_quote_component(quote, quote_max));
        }

        if media_count > 0 && !gallery_urls.is_empty() {
            let items: Vec<serde_json::Value> = gallery_urls
                .iter()
                .take(media_count)
                .enumerate()
                .map(|(index, url)| {
                    let alt = descriptions
                        .get(index)
                        .map(|text| text.trim())
                        .filter(|text| !text.is_empty());
                    let mut item = serde_json::json!({"media": {"url": url}});
                    if let Some(alt) = alt {
                        item["description"] = serde_json::json!(truncate_summary(alt, 120));
                    }
                    item
                })
                .collect();
            components.push(serde_json::json!({"type": 12, "items": items}));
        }

        let value = serde_json::json!({
            "component": {"type": 17, "accent_color": 5_793_266, "components": components}
        });
        let text = serde_json::to_string(&value).ok()?;
        (text.len() <= 3000).then_some(text)
    };

    let count = gallery_urls.len();
    let attempts = [
        (count, 280, 400, 240, true, true),
        (count.min(4), 280, 400, 240, true, true),
        (count.min(2), 200, 300, 180, true, true),
        (1, 200, 300, 180, true, true),
        (0, 200, 300, 180, true, true),
        (0, 140, 220, 140, true, true),
        (0, 100, 160, 100, true, true),
        (0, 70, 120, 80, true, true),
        (0, 60, 100, 60, true, true),
        (0, 60, 100, 60, false, true),
        (0, 60, 100, 60, true, false),
        (0, 60, 0, 0, false, false),
    ];
    attempts.into_iter().find_map(
        |(media, body, translation, quote, keep_quote, keep_translation)| {
            build(
                media,
                body,
                translation,
                quote,
                keep_quote,
                keep_translation,
            )
        },
    )
}

fn public_card_with_web(
    _web_host: Option<&str>,
    _host: &str,
) -> nodus_ui::components::card_renderer::CardRenderer {
    // The surrounding `RouteView`/paint has already provided the public link hosts for this
    // source, so the shared card tree resolves the same addresses without a wrapper div.
    Arc::new(|status, gallery| crate::rows::status_card_view(&status, None, gallery))
}

/// An account reached from a public post, with its public metadata fields and posts.
#[cfg(test)]
pub fn render_public_account(
    assets: &document::Assets,
    host: &str,
    id: &str,
    account: nodus_client_core::model::Account,
    statuses: Vec<nodus_client_core::model::Status>,
) -> String {
    render_public_account_tab(
        assets,
        host,
        id,
        account,
        statuses,
        nodus_web::shared::router::ProfileTab::Posts,
    )
}

/// An account reached from a public post, opened on a specific profile tab.
#[cfg(test)]
pub fn render_public_account_tab(
    assets: &document::Assets,
    host: &str,
    id: &str,
    account: nodus_client_core::model::Account,
    statuses: Vec<nodus_client_core::model::Status>,
    tab: nodus_web::shared::router::ProfileTab,
) -> String {
    render_public_account_tab_pinned(assets, host, id, account, statuses, None, None, false, tab)
}

/// An account reached from a public post, with the pinned posts and page cursor already read.
#[expect(
    clippy::too_many_arguments,
    reason = "one public profile entry needs the target, fetched lists, page cursor, pending state, and tab"
)]
pub fn render_public_account_tab_pinned(
    assets: &document::Assets,
    host: &str,
    id: &str,
    account: nodus_client_core::model::Account,
    statuses: Vec<nodus_client_core::model::Status>,
    pinned_statuses: Option<Vec<nodus_client_core::model::Status>>,
    cursor: Option<&str>,
    backfill_pending: bool,
    tab: nodus_web::shared::router::ProfileTab,
) -> String {
    render_public_account_with_web_tab_pinned(
        assets,
        document::instance_host().as_deref(),
        host,
        id,
        account,
        statuses,
        pinned_statuses,
        cursor,
        backfill_pending,
        tab,
    )
}

/// The public account paint with an explicit Nodus host for a test.
#[cfg(test)]
pub(crate) fn render_public_account_with_web(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    account: nodus_client_core::model::Account,
    statuses: Vec<nodus_client_core::model::Status>,
) -> String {
    render_public_account_with_web_tab(
        assets,
        web_host,
        host,
        id,
        account,
        statuses,
        nodus_web::shared::router::ProfileTab::Posts,
    )
}

#[cfg(test)]
pub(crate) fn render_public_account_with_web_tab(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    account: nodus_client_core::model::Account,
    statuses: Vec<nodus_client_core::model::Status>,
    tab: nodus_web::shared::router::ProfileTab,
) -> String {
    render_public_account_with_web_tab_pinned(
        assets, web_host, host, id, account, statuses, None, None, false, tab,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "one public profile renderer needs the target, fetched lists, tab and web host"
)]
pub(crate) fn render_public_account_with_web_tab_pinned(
    assets: &document::Assets,
    web_host: Option<&str>,
    host: &str,
    id: &str,
    mut account: nodus_client_core::model::Account,
    mut statuses: Vec<nodus_client_core::model::Status>,
    mut pinned_statuses: Option<Vec<nodus_client_core::model::Status>>,
    cursor: Option<&str>,
    backfill_pending: bool,
    tab: nodus_web::shared::router::ProfileTab,
) -> String {
    nodus_ui::html::sanitize_account(&mut account);
    for status in &mut statuses {
        nodus_ui::html::sanitize_status(status);
    }
    if let Some(pinned) = pinned_statuses.as_mut() {
        for status in pinned {
            nodus_ui::html::sanitize_status(status);
        }
    }
    let path = format!("/accounts/{host}/{id}{}", tab.suffix());
    let route = if tab == nodus_web::shared::router::ProfileTab::Posts {
        Route::Account(format!("{host}/{id}"))
    } else {
        Route::AccountTab {
            id: format!("{host}/{id}"),
            tab,
        }
    };
    let island = serde_json::json!({
        "kind": "public_account",
        "host": host,
        "segment": id,
        "tab": profile_tab_name(tab),
        "account": &account,
        "statuses": &statuses,
        "pinned_statuses": &pinned_statuses,
        "cursor": cursor,
        "backfill_pending": backfill_pending,
    });
    let inner = painted_with_web_host(web_host, Some(host), || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime: StaticRuntime::profile(
                account.clone(),
                None,
                statuses,
                cursor.map(std::borrow::ToOwned::to_owned),
                pinned_statuses,
                backfill_pending,
            ),
            route,
            card: public_card_with_web(web_host, host),
            header: None,
            banner: None,
        })
    });
    let noindex = account.noindex == Some(true);
    let handle = format!("@{}", account.acct.trim_start_matches('@'));
    let display = if account.display_name.trim().is_empty() {
        handle.clone()
    } else {
        format!("{} ({handle})", account.display_name.trim())
    };
    let bio = plain_summary(&account.note);
    let meta_description = if bio.is_empty() {
        format!("{display} on Nodus")
    } else {
        truncate_summary(&bio, 300)
    };
    let meta_images = if account.avatar.trim().is_empty() {
        Vec::new()
    } else {
        social_media_url(&account.avatar, web_host)
            .into_iter()
            .collect()
    };
    let account_path = format!(
        "{}{}",
        document::link_hosts_for(web_host, None, Some(host)).account_path(&account.acct),
        tab.suffix()
    );
    let meta_url =
        web_host.map(|host| format!("https://{}{account_path}", host.trim_end_matches('/')));
    let meta = document::SocialMeta {
        title: Some(display.clone()),
        description: meta_description,
        images: meta_images,
        url: meta_url,
        kind: "profile",
        discord_component: None,
    };
    let image_preloads = profile_image_preloads(&account);
    document::page_of_public_meta_preloads_island(
        assets,
        &path,
        &display,
        &inner,
        noindex,
        Some(&meta),
        &image_preloads,
        Some(island.to_string()),
    )
}

fn profile_image_preloads(account: &nodus_client_core::model::Account) -> Vec<String> {
    let mut out = Vec::new();
    let header = nodus_ui::picture::banner(&account.header);
    if !header.trim().is_empty() {
        out.push(header);
    }
    let avatar = nodus_ui::picture::avatar(&account.avatar);
    if !avatar.trim().is_empty() {
        out.push(avatar);
    }
    out
}

/// The last route seam: any path the data readers did not claim is drawn by the same
/// `RouteView` the browser will mount, with no prefetched answers.
#[allow(dead_code)]
pub fn render_unclaimed(assets: &document::Assets, acct: &str, staff: bool, path: &str) -> String {
    render_unclaimed_with_style(
        assets,
        &document::Reader::of_handle(acct),
        staff,
        path,
        None,
    )
}

/// Same as `render_unclaimed`, framing the screen with the active account's `SessionStyle`.
///
/// The screen is painted with the reader's capability answer in scope, as the shell paints
/// above are: the settings sidebar, its sections and the door into the layout editor read
/// that answer, and one that arrives here as the permissive `None` would draw a section or
/// a link the browser's own frame then takes back.
pub fn render_unclaimed_with_style(
    assets: &document::Assets,
    reader: &document::Reader,
    staff: bool,
    path: &str,
    style: Option<&SessionStyle>,
) -> String {
    let route = Route::from_path(path);
    let title = Screen::of_path(path)
        .map(|screen| screen.title.to_owned())
        .unwrap_or_else(|| "Nodus".to_owned());
    let resolved_style = style.cloned().unwrap_or_default();
    let inner = painted_shell(reader, || {
        nodus_route::route::RouteView(nodus_route::route::RouteViewProps {
            runtime: StaticRuntime::signed_in_with_style(reader, resolved_style),
            route,
            card: card(),
            header: None,
            banner: None,
        })
    });
    document::page_of_with_style(
        assets,
        reader,
        staff,
        path,
        title.as_str(),
        &inner,
        document::capability_seed(&reader.host),
        style,
    )
}

#[cfg(test)]
mod painting {
    use leptos::prelude::{ElementChild as _, Get as _};
    use nodus_client_core::model::ProfilePostFilter;

    use super::painted;

    /// A page built *outside* the owner panics the moment a list has a row in it:
    /// `panicked at leptos/src/for_loop.rs:138: no reactive owner`. Building it inside
    /// `painted`'s closure is the fix, and this test is the shape of that fix.
    #[test]
    fn a_for_with_a_row_is_built_inside_the_owner() {
        let html = painted(|| {
            let items = leptos::prelude::Signal::derive(|| vec![1_u8, 2]);
            leptos::prelude::IntoView::into_view(
                leptos::html::ul().child(leptos::prelude::For(
                    leptos::prelude::ForProps::builder()
                        .each(move || items.get())
                        .key(|value: &u8| *value)
                        .children(|value: u8| leptos::html::li().child(value.to_string()))
                        .build(),
                )),
            )
        });

        assert!(html.contains("<li>1</li>"), "{html}");
    }

    /// The settings shell heads the page with the section's own name and sentence, so
    /// `/settings/instance` tells a reader they are on the instance page instead of
    /// repeating the one word every settings route used to show.
    #[test]
    fn the_instance_settings_page_names_itself() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let html = super::render_unclaimed(&assets, "ada", false, "/settings/instance");

        assert!(
            html.contains("<h1 class=\"text-lg font-semibold\">Instance</h1>"),
            "{html}"
        );
        assert!(
            html.contains("What this server says about itself, and this app’s settings."),
            "{html}"
        );
        assert!(!html.contains(">Settings</h1>"), "{html}");
        assert!(html.contains("aria-label=\"Settings\""), "{html}");
    }

    /// The Appearance section's door into the layout editor follows the answer the sidebar
    /// reads: a Nodus host serves the editor, and a Mastodon baseline paints the sentence
    /// instead of a link that would only repeat it.
    #[test]
    fn the_appearance_page_links_to_the_layout_editor_only_where_nodus_is_served() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let nodus_host = "pages-appearance-nodus.test";
        crate::capabilities::remember_for_test(
            nodus_host,
            nodus_ui::capabilities::Capabilities::from_parts("0.1.0", &["pages".to_owned()]),
        );
        let served = super::render_unclaimed(
            &assets,
            &format!("ada@{nodus_host}"),
            false,
            "/settings/appearance",
        );
        assert!(
            served.contains(r#"href="/settings/styling/editor"#),
            "{served}"
        );

        let mastodon_host = "pages-appearance-mastodon.test";
        crate::capabilities::remember_for_test(
            mastodon_host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let refused = super::render_unclaimed(
            &assets,
            &format!("ada@{mastodon_host}"),
            false,
            "/settings/appearance",
        );
        assert!(
            !refused.contains(r#"href="/settings/styling/editor"#),
            "{refused}"
        );
        assert!(
            refused.contains("The visual editor is served by Nodus"),
            "{refused}"
        );
    }

    /// Every shell route paints its rail from the reader's capability answer, not the
    /// permissive default: a Mastodon baseline serves Lists but keeps no Libraries, so the
    /// adopted tree must not carry a Libraries door the browser's first frame drops.
    #[test]
    fn the_shell_routes_gate_the_rail_on_the_readers_capability_answer() {
        let host = "pages-shell-capabilities.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let acct = format!("ada@{host}");
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let rendered = [
            (
                "lists",
                super::render_lists_with_style(
                    &assets,
                    &reader(&acct),
                    false,
                    "/lists",
                    "Lists",
                    Vec::new(),
                    None,
                    true,
                ),
            ),
            (
                "notifications",
                super::render_notifications_with_style(
                    &assets,
                    &reader(&acct),
                    false,
                    "/notifications",
                    "Notifications",
                    Vec::new(),
                    None,
                    None,
                    true,
                ),
            ),
            (
                "conversations",
                super::render_conversations_with_style(
                    &assets,
                    &reader(&acct),
                    false,
                    "/messages",
                    "Messages",
                    Vec::new(),
                    None,
                    None,
                    true,
                ),
            ),
            (
                "saved",
                super::render_saved_with_style(
                    &assets,
                    &reader(&acct),
                    false,
                    "/saved/favourites",
                    false,
                    Vec::new(),
                    None,
                    None,
                    true,
                ),
            ),
        ];
        for (name, html) in rendered {
            assert!(
                html.contains("href=\"/lists\""),
                "{name} dropped a served door: {html}"
            );
            assert!(
                !html.contains("href=\"/libraries\""),
                "{name} drew a refused door: {html}"
            );
        }
    }

    /// `/lists` is painted by `nodus-shell` on both sides, so under the switch the
    /// document must carry the same markers `/home` does. Without the switch the body is
    /// still the shell paint, but the browser must swap rather than adopt it.
    #[test]
    fn the_lists_shell_claims_hydration_only_when_the_switch_allows_it() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let plain = super::render_lists_with_style(
            &assets,
            &reader("ada"),
            false,
            "/lists",
            "Lists",
            Vec::new(),
            None,
            false,
        );
        assert!(!plain.contains("data-hydrate"), "{plain}");
        assert!(!plain.contains("data-shell"), "{plain}");
        // The switch-off body is still the shell paint; only its claim is withheld.
        assert!(plain.contains("id=\"nodus-shell\""), "{plain}");

        let marked = super::render_lists_with_style(
            &assets,
            &reader("ada"),
            false,
            "/lists",
            "Lists",
            Vec::new(),
            None,
            true,
        );
        assert!(
            marked.contains("id=\"app\" data-hydrate data-shell"),
            "{marked}"
        );
        assert!(marked.contains("\"kind\":\"lists\""), "{marked}");
        assert!(marked.contains("\"path\":\"/lists\""), "{marked}");
    }

    /// `/notifications` adopts the shell the same way `/lists` does. A missing marker
    /// here would send the browser down the swap path and leave the route hand-painted,
    /// which the client's card slots cannot be adopted from.
    #[test]
    fn the_notifications_shell_claims_hydration_only_when_the_switch_allows_it() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let plain = super::render_notifications_with_style(
            &assets,
            &reader("ada"),
            false,
            "/notifications",
            "Notifications",
            Vec::new(),
            None,
            None,
            false,
        );
        assert!(!plain.contains("data-hydrate"), "{plain}");
        assert!(!plain.contains("data-shell"), "{plain}");
        // The switch-off body is still the shell paint; only its claim is withheld.
        assert!(plain.contains("id=\"nodus-shell\""), "{plain}");

        let marked = super::render_notifications_with_style(
            &assets,
            &reader("ada"),
            false,
            "/notifications",
            "Notifications",
            Vec::new(),
            None,
            None,
            true,
        );
        assert!(
            marked.contains("id=\"app\" data-hydrate data-shell"),
            "{marked}"
        );
        assert!(marked.contains("\"kind\":\"notifications\""), "{marked}");
        assert!(marked.contains("\"path\":\"/notifications\""), "{marked}");
    }

    /// Both saved shelves are read-only lists whose shape the paint knows, so they adopt
    /// the shell. The card must be the client's view, not the plain row, or the browser
    /// will meet a share button the paint never drew.
    #[test]
    fn the_saved_shelves_claim_hydration_only_when_the_switch_allows_it() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let account = test_account("1", "Ada", "bio");
        let status = test_status("10", "saved", &account);

        for (bookmarks, path, kind) in [
            (false, "/saved/favourites", "favourites"),
            (true, "/saved/bookmarks", "bookmarks"),
        ] {
            let plain = super::render_saved_with_style(
                &assets,
                &reader("ada"),
                false,
                path,
                bookmarks,
                vec![status.clone()],
                None,
                None,
                false,
            );
            assert!(!plain.contains("data-hydrate"), "{plain}");
            assert!(!plain.contains("data-shell"), "{plain}");
            // The switch-off body is still the shell paint; only its claim is withheld.
            assert!(plain.contains("id=\"nodus-shell\""), "{plain}");
            assert!(
                plain.contains("aria-label=\"Copy link\""),
                "the painted card must carry the client's share slot: {plain}"
            );

            let marked = super::render_saved_with_style(
                &assets,
                &reader("ada"),
                false,
                path,
                bookmarks,
                vec![status.clone()],
                None,
                None,
                true,
            );
            assert!(
                marked.contains("id=\"app\" data-hydrate data-shell"),
                "{marked}"
            );
            assert!(marked.contains(&format!("\"kind\":\"{kind}\"")), "{marked}");
            assert!(marked.contains(&format!("\"path\":\"{path}\"")), "{marked}");
        }
    }

    /// The conversation list is painted from data both sides know; `muted` is the only
    /// browser read and it starts empty on both sides, so the row nodes match.
    #[test]
    fn the_messages_shell_claims_hydration_only_when_the_switch_allows_it() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let conversation = nodus_client_core::model::Conversation {
            id: "c1".to_owned(),
            unread: true,
            accounts: vec![test_account("1", "Ada", "bio")],
            last_status: None,
        };

        let plain = super::render_conversations_with_style(
            &assets,
            &reader("ada"),
            false,
            "/messages",
            "Messages",
            vec![conversation.clone()],
            Some("conv-next-77".to_owned()),
            None,
            false,
        );
        assert!(!plain.contains("data-hydrate"), "{plain}");
        assert!(!plain.contains("data-shell"), "{plain}");
        assert!(plain.contains("id=\"nodus-shell\""), "{plain}");
        assert!(plain.contains("Ada"), "{plain}");

        let marked = super::render_conversations_with_style(
            &assets,
            &reader("ada"),
            false,
            "/messages",
            "Messages",
            vec![conversation],
            Some("conv-next-77".to_owned()),
            None,
            true,
        );
        assert!(
            marked.contains("id=\"app\" data-hydrate data-shell"),
            "{marked}"
        );
        assert!(marked.contains("\"kind\":\"conversations\""), "{marked}");
        assert!(marked.contains("\"path\":\"/messages\""), "{marked}");
        assert!(marked.contains("\"cursor\":\"conv-next-77\""), "{marked}");
    }

    /// Scheduled posts are a plain read-only list; the only paint/mount difference is the
    /// text of the relative age, which adoption does not compare.
    #[test]
    fn the_scheduled_shell_claims_hydration_only_when_the_switch_allows_it() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let status = nodus_client_core::model::ScheduledStatus {
            id: "s1".to_owned(),
            scheduled_at: "2026-01-01T00:00:00Z".to_owned(),
            params: nodus_client_core::model::ScheduledParams {
                text: "later".to_owned(),
                ..nodus_client_core::model::ScheduledParams::default()
            },
        };

        let plain = super::render_scheduled_with_style(
            &assets,
            &reader("ada"),
            false,
            "/scheduled",
            "Scheduled",
            vec![status.clone()],
            None,
            false,
        );
        assert!(!plain.contains("data-hydrate"), "{plain}");
        assert!(!plain.contains("data-shell"), "{plain}");
        assert!(plain.contains("id=\"nodus-shell\""), "{plain}");

        let marked = super::render_scheduled_with_style(
            &assets,
            &reader("ada"),
            false,
            "/scheduled",
            "Scheduled",
            vec![status],
            None,
            true,
        );
        assert!(
            marked.contains("id=\"app\" data-hydrate data-shell"),
            "{marked}"
        );
        assert!(marked.contains("\"kind\":\"scheduled\""), "{marked}");
        assert!(marked.contains("\"path\":\"/scheduled\""), "{marked}");
    }

    /// The directory paints the local page, which is the page `DirectoryScreen` starts on.
    #[test]
    fn the_directory_shell_claims_hydration_only_when_the_switch_allows_it() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let account = test_account("1", "Ada", "bio");

        let plain = super::render_directory_with_style(
            &assets,
            &reader("ada"),
            false,
            "/directory",
            "Directory",
            vec![account.clone()],
            None,
            false,
        );
        assert!(!plain.contains("data-hydrate"), "{plain}");
        assert!(!plain.contains("data-shell"), "{plain}");
        assert!(plain.contains("id=\"nodus-shell\""), "{plain}");

        let marked = super::render_directory_with_style(
            &assets,
            &reader("ada"),
            false,
            "/directory",
            "Directory",
            vec![account],
            None,
            true,
        );
        assert!(
            marked.contains("id=\"app\" data-hydrate data-shell"),
            "{marked}"
        );
        assert!(marked.contains("\"kind\":\"directory\""), "{marked}");
        assert!(marked.contains("\"path\":\"/directory\""), "{marked}");
    }

    /// The other routes are hand-painted chrome that the client swaps out, so they must
    /// not promise adoption: a marker here would make the browser walk a different tree.
    #[test]
    fn a_hand_painted_route_never_claims_hydration() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let html = super::render_unclaimed(&assets, "ada", false, "/settings/instance");

        assert!(!html.contains("data-hydrate"), "{html}");
        assert!(!html.contains("data-shell"), "{html}");
        assert!(!html.contains("id=\"nodus-shell\""), "{html}");
    }

    #[test]
    fn render_account_and_public_pages_sanitize_xss_payloads() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let account = nodus_client_core::model::Account {
            id: "1".to_owned(),
            acct: "alice@example.org".to_owned(),
            display_name: "Alice".to_owned(),
            note: "<p>bio</p><img src=x onerror=\"alert(1)\"><script>steal()</script>".to_owned(),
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
            fields: Vec::new(),
            discoverable: None,
            indexable: None,
            noindex: None,
            also_known_as: Vec::new(),
            moved_to: None,
            emojis: Vec::new(),
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        };
        let status = nodus_client_core::model::Status {
            id: "10".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: "<p>post</p><img src=x onerror=\"steal()\"><a href=\"https://example.com/:wave:\">go</a>".to_owned(),
            visibility: nodus_client_core::model::Visibility::Public,
            account: account.clone(),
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
            emojis: vec![nodus_client_core::model::CustomEmoji {
                shortcode: "wave".to_owned(),
                url: "https://cdn.test/wave.png".to_owned(),
                static_url: None,
            }],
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
        };

        let profile_html = super::render_account(
            &assets,
            "me@example.org",
            false,
            &account,
            std::slice::from_ref(&status),
            None,
        );
        assert!(!profile_html.contains("onerror"), "{profile_html}");
        assert!(!profile_html.contains("steal()"), "{profile_html}");
        assert!(
            profile_html.contains("href=\"https://example.com/:wave:\""),
            "{profile_html}"
        );

        let public_thread_html = super::render_public_thread(
            &assets,
            "example.org",
            "10",
            status,
            nodus_client_core::model::Context::default(),
        );
        assert!(
            !public_thread_html.contains("onerror"),
            "{public_thread_html}"
        );
        assert!(
            !public_thread_html.contains("steal()"),
            "{public_thread_html}"
        );
    }

    fn test_assets() -> crate::document::Assets {
        crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        }
    }

    /// A reader known only by its handle, for fixtures that model no session.
    fn reader(acct: &str) -> crate::document::Reader {
        crate::document::Reader::of_handle(acct)
    }

    /// A reader as sign-in records it: its handle plus the instance it signed into.
    fn session_reader(host: &str, acct: &str) -> crate::document::Reader {
        crate::document::Reader {
            host: host.to_owned(),
            acct: acct.to_owned(),
            ..crate::document::Reader::of_handle(acct)
        }
    }

    fn test_account(id: &str, name: &str, bio: &str) -> nodus_client_core::model::Account {
        nodus_client_core::model::Account {
            id: id.to_owned(),
            acct: format!("{name}@pages.example"),
            display_name: name.to_owned(),
            note: format!("<p>{bio}</p>"),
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
            fields: Vec::new(),
            discoverable: None,
            indexable: None,
            noindex: None,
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

    fn test_status(
        id: &str,
        body: &str,
        account: &nodus_client_core::model::Account,
    ) -> nodus_client_core::model::Status {
        nodus_client_core::model::Status {
            id: id.to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: format!("<p>{body}</p>"),
            visibility: nodus_client_core::model::Visibility::Public,
            account: account.clone(),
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

    /// A transport with no network: it counts the calls the render makes.
    ///
    /// The counters are split by read shape because the point of the handle route is not
    /// only "fewer calls" but "this call and not that one": a profile must never pay a
    /// lookup when the page read can resolve the handle itself.
    struct CountingReads {
        account: nodus_client_core::model::Account,
        statuses: Vec<nodus_client_core::model::Status>,
        pinned_statuses: Vec<nodus_client_core::model::Status>,
        relationship: Option<nodus_client_core::model::Relationship>,
        context: nodus_client_core::model::Context,
        backfill_pending: bool,
        context_next: Option<String>,
        calls: std::cell::Cell<usize>,
        lookups: std::cell::Cell<usize>,
        page_reads: std::cell::Cell<usize>,
        handle_reads: std::cell::Cell<usize>,
        pinned_page_reads: std::cell::Cell<usize>,
        pinned_handle_reads: std::cell::Cell<usize>,
        pinned_status_reads: std::cell::Cell<usize>,
        handles: std::cell::RefCell<Vec<String>>,
        pinned_handles: std::cell::RefCell<Vec<String>>,
        filters: std::cell::RefCell<Vec<ProfilePostFilter>>,
        handle_error: Option<String>,
    }

    impl CountingReads {
        fn new(
            account: nodus_client_core::model::Account,
            statuses: Vec<nodus_client_core::model::Status>,
        ) -> Self {
            Self {
                account,
                statuses,
                pinned_statuses: Vec::new(),
                relationship: None,
                context: nodus_client_core::model::Context::default(),
                backfill_pending: false,
                context_next: None,
                calls: std::cell::Cell::new(0),
                lookups: std::cell::Cell::new(0),
                page_reads: std::cell::Cell::new(0),
                handle_reads: std::cell::Cell::new(0),
                pinned_page_reads: std::cell::Cell::new(0),
                pinned_handle_reads: std::cell::Cell::new(0),
                pinned_status_reads: std::cell::Cell::new(0),
                handles: std::cell::RefCell::new(Vec::new()),
                pinned_handles: std::cell::RefCell::new(Vec::new()),
                filters: std::cell::RefCell::new(Vec::new()),
                handle_error: None,
            }
        }

        fn count(&self) -> usize {
            self.calls.get()
        }

        fn hit(&self) {
            self.calls.set(self.calls.get() + 1);
        }

        fn filtered_statuses(
            &self,
            filter: ProfilePostFilter,
        ) -> Vec<nodus_client_core::model::Status> {
            nodus_client_core::model::ProfilePostQuery {
                filter,
                ..nodus_client_core::model::ProfilePostQuery::default()
            }
            .apply_local(self.statuses.clone())
        }

        fn page(&self, filter: ProfilePostFilter) -> super::ProfilePage {
            super::ProfilePage {
                account: self.account.clone(),
                statuses: self.filtered_statuses(filter),
                relationship: self.relationship.clone(),
                page: crate::mastodon::PageCursors {
                    next: Some("next-page".to_owned()),
                    prev: None,
                },
                backfill_pending: self.backfill_pending,
            }
        }

        fn pinned_page(&self) -> super::ProfilePage {
            super::ProfilePage {
                account: self.account.clone(),
                statuses: self.pinned_statuses.clone(),
                relationship: self.relationship.clone(),
                page: crate::mastodon::PageCursors {
                    next: None,
                    prev: None,
                },
                backfill_pending: false,
            }
        }
    }

    impl super::EntityReads for CountingReads {
        async fn search(
            &self,
            _query: &str,
        ) -> Result<nodus_client_core::model::SearchResults, String> {
            self.hit();
            self.lookups.set(self.lookups.get() + 1);
            Ok(nodus_client_core::model::SearchResults {
                accounts: vec![self.account.clone()],
                ..nodus_client_core::model::SearchResults::default()
            })
        }

        async fn account(&self, _id: &str) -> Result<nodus_client_core::model::Account, String> {
            self.hit();
            Ok(self.account.clone())
        }

        async fn account_statuses(
            &self,
            _id: &str,
            _limit: u16,
            filter: ProfilePostFilter,
        ) -> Result<(Vec<nodus_client_core::model::Status>, Option<String>), String> {
            self.hit();
            self.filters.borrow_mut().push(filter);
            Ok((self.filtered_statuses(filter), None))
        }

        async fn account_statuses_pinned(
            &self,
            _id: &str,
            _limit: u16,
        ) -> Result<(Vec<nodus_client_core::model::Status>, Option<String>), String> {
            self.hit();
            self.pinned_status_reads
                .set(self.pinned_status_reads.get() + 1);
            Ok((self.pinned_statuses.clone(), None))
        }

        async fn status(&self, _id: &str) -> Result<nodus_client_core::model::Status, String> {
            self.hit();
            self.statuses
                .first()
                .cloned()
                .ok_or_else(|| "none".to_owned())
        }

        async fn context(&self, _id: &str) -> Result<nodus_client_core::model::Context, String> {
            self.hit();
            Ok(self.context.clone())
        }

        async fn profile_page(
            &self,
            _id: &str,
            _limit: u16,
            filter: ProfilePostFilter,
        ) -> Result<super::ProfilePage, String> {
            self.hit();
            self.page_reads.set(self.page_reads.get() + 1);
            self.filters.borrow_mut().push(filter);
            Ok(self.page(filter))
        }

        async fn profile_page_pinned(
            &self,
            _id: &str,
            _limit: u16,
        ) -> Result<super::ProfilePage, String> {
            self.hit();
            self.pinned_page_reads.set(self.pinned_page_reads.get() + 1);
            Ok(self.pinned_page())
        }

        async fn profile_page_by_handle(
            &self,
            handle: &str,
            _limit: u16,
            filter: ProfilePostFilter,
        ) -> Result<super::ProfilePage, String> {
            self.hit();
            self.handle_reads.set(self.handle_reads.get() + 1);
            self.filters.borrow_mut().push(filter);
            self.handles.borrow_mut().push(handle.to_owned());
            if let Some(error) = &self.handle_error {
                return Err(error.clone());
            }
            Ok(self.page(filter))
        }

        async fn profile_page_by_handle_pinned(
            &self,
            handle: &str,
            _limit: u16,
        ) -> Result<super::ProfilePage, String> {
            self.hit();
            self.pinned_handle_reads
                .set(self.pinned_handle_reads.get() + 1);
            self.pinned_handles.borrow_mut().push(handle.to_owned());
            if let Some(error) = &self.handle_error {
                return Err(error.clone());
            }
            Ok(self.pinned_page())
        }

        async fn status_page(&self, _id: &str) -> Result<super::StatusPage, String> {
            self.hit();
            let status = self
                .statuses
                .first()
                .cloned()
                .ok_or_else(|| "none".to_owned())?;
            Ok(super::StatusPage {
                status,
                ancestors: self.context.ancestors.clone(),
                descendants: self.context.descendants.clone(),
                context: crate::mastodon::ContextCursors {
                    next: self.context_next.clone(),
                },
                backfill_pending: self.backfill_pending,
            })
        }
    }

    #[tokio::test]
    async fn a_pages_profile_is_one_call_and_paints_name_bio_and_first_post() {
        crate::capabilities::remember_for_test(
            "pages.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let first = test_status("10", "First post body", &alice);
        let mut reads = CountingReads::new(alice, vec![first]);
        reads.relationship = Some(nodus_client_core::model::Relationship {
            id: nodus_client_core::model::LocalId("viewer".to_owned()),
            following: true,
            requested: false,
            followed_by: false,
            blocking: false,
            blocked_by: false,
            muting: false,
            muting_notifications: false,
            domain_blocking: false,
            endorsed: false,
        });
        reads.backfill_pending = true;

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@pages.example"),
            false,
            "/accounts/1",
            None,
        )
        .await
        .expect("the pages profile paints");

        assert_eq!(
            reads.count(),
            2,
            "one profile render reads the page and its pinned statuses"
        );
        assert_eq!(reads.page_reads.get(), 1, "the id form is one page read");
        assert_eq!(
            reads.pinned_page_reads.get(),
            1,
            "the Posts tab also reads the pinned page"
        );
        assert_eq!(reads.handle_reads.get(), 0, "an id is not a handle");
        assert_eq!(reads.lookups.get(), 0, "an id needs no lookup");
        assert!(html.contains("Alice Example"), "{html}");
        assert!(html.contains("Writer of things"), "{html}");
        assert!(html.contains("First post body"), "{html}");
        assert!(html.contains("\"relationship\""), "{html}");
        assert!(
            html.contains("\"backfill_pending\":true"),
            "the profile island carries the origin's pending state: {html}"
        );
    }

    #[tokio::test]
    async fn a_pages_profile_paints_pinned_posts_above_the_timeline_without_duplicates() {
        crate::capabilities::remember_for_test(
            "pages.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut pinned = test_status("10", "Pinned post body", &alice);
        pinned.pinned = Some(true);
        let regular = test_status("11", "Regular post body", &alice);
        let mut reads = CountingReads::new(alice, vec![pinned.clone(), regular]);
        reads.pinned_statuses = vec![pinned];

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@pages.example"),
            false,
            "/accounts/1",
            None,
        )
        .await
        .expect("the pages profile paints pinned posts");

        assert_eq!(reads.pinned_page_reads.get(), 1, "pinned idle read once");
        let body = html
            .split("<script id=\"nodus-page\"")
            .next()
            .unwrap_or(&html);
        let pinned_section = body
            .find("data-profile-pinned")
            .expect("pinned section painted");
        let pinned_body = body
            .find("Pinned post body")
            .expect("pinned status painted");
        let regular_body = body
            .find("Regular post body")
            .expect("regular status painted");
        assert!(pinned_section < pinned_body, "{body}");
        assert!(pinned_body < regular_body, "pinned posts lead: {body}");
        assert_eq!(
            body.matches("Pinned post body").count(),
            1,
            "pinned status must not repeat in the regular list: {body}"
        );
        assert!(
            html.contains("\"pinned_statuses\""),
            "island carries pinned statuses for hydration: {html}"
        );
    }

    #[tokio::test]
    async fn a_pages_media_tab_profile_reads_only_media_and_paints_the_media_tab() {
        crate::capabilities::remember_for_test(
            "pages.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut media = test_status("10", "Media post body", &alice);
        media.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: false,
            processing_state: None,
            processing_progress: None,
        }];
        let plain = test_status("11", "Plain post body", &alice);
        let reads = CountingReads::new(alice, vec![media, plain]);

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@pages.example"),
            false,
            "/accounts/1/media",
            None,
        )
        .await
        .expect("the pages media profile paints");

        assert_eq!(reads.count(), 1, "one request for the media tab paint");
        assert_eq!(
            reads.pinned_page_reads.get(),
            0,
            "the Media tab does not read the pinned page"
        );
        assert_eq!(
            reads.filters.borrow().as_slice(),
            &[ProfilePostFilter::MediaOnly],
            "the Media tab asks the instance with only_media"
        );
        assert!(html.contains("Media post body"), "{html}");
        assert!(!html.contains("Plain post body"), "{html}");
        assert!(html.contains(">Media</a>"), "{html}");
    }

    #[tokio::test]
    async fn a_pages_handle_media_tab_keeps_the_handle_and_reads_only_media() {
        crate::capabilities::remember_for_test(
            "pages.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut first = test_status("10", "Media post body", &alice);
        first.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: false,
            processing_state: None,
            processing_progress: None,
        }];
        let reads = CountingReads::new(alice, vec![first]);

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@pages.example"),
            false,
            "/accounts/pages.example/alice/media",
            None,
        )
        .await
        .expect("the pages handle media profile paints");

        assert_eq!(reads.count(), 1, "one request for a handle media paint");
        assert_eq!(
            reads.pinned_handle_reads.get(),
            0,
            "the Media tab does not read pinned posts"
        );
        assert_eq!(
            reads.filters.borrow().as_slice(),
            &[ProfilePostFilter::MediaOnly]
        );
        assert_eq!(
            reads.handles.borrow().first().map(String::as_str),
            Some("alice@pages.example")
        );
        assert!(html.contains("Media post body"), "{html}");
    }

    #[tokio::test]
    async fn a_pages_handle_profile_is_one_page_read_and_no_lookup() {
        crate::capabilities::remember_for_test(
            "pages.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let first = test_status("10", "First post body", &alice);
        let reads = CountingReads::new(alice, vec![first]);

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@pages.example"),
            false,
            "/accounts/pages.example/alice",
            None,
        )
        .await
        .expect("the pages handle profile paints");

        assert_eq!(
            reads.count(),
            2,
            "a handle profile reads the page and its pinned statuses"
        );
        assert_eq!(
            reads.lookups.get(),
            0,
            "the page read resolves the handle, so no lookup is paid"
        );
        assert_eq!(reads.page_reads.get(), 0, "a handle is not read by id");
        assert_eq!(reads.handle_reads.get(), 1, "one handle-shaped page read");
        assert_eq!(
            reads.pinned_handle_reads.get(),
            1,
            "the pinned handle read resolves through the same handle"
        );
        assert_eq!(
            reads.pinned_handles.borrow().first().map(String::as_str),
            Some("alice@pages.example")
        );
        assert_eq!(
            reads.handles.borrow().first().map(String::as_str),
            Some("alice@pages.example"),
            "the handle names the account and its own instance"
        );
        assert!(html.contains("Alice Example"), "{html}");
        assert!(html.contains("First post body"), "{html}");
    }

    #[tokio::test]
    async fn a_handle_profile_without_pages_still_pays_the_lookup() {
        let mut alice = test_account("1", "alice", "Writer of things");
        alice.acct = "alice@legacy.example".to_owned();
        let first = test_status("10", "First post body", &alice);
        let reads = CountingReads::new(alice, vec![first]);

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@legacy.example"),
            false,
            "/accounts/legacy.example/alice",
            None,
        )
        .await
        .expect("the pre-pages handle profile paints");

        assert_eq!(reads.lookups.get(), 1, "the fallback still looks up");
        assert_eq!(
            reads.handle_reads.get(),
            0,
            "the fallback has no handle read"
        );
        assert_eq!(reads.page_reads.get(), 0, "the fallback has no page read");
        assert_eq!(
            reads.pinned_status_reads.get(),
            1,
            "the fallback reads pinned posts too"
        );
        assert_eq!(
            reads.count(),
            4,
            "lookup plus the account, posts and pinned reads"
        );
        assert!(html.contains("First post body"), "{html}");
    }

    #[tokio::test]
    async fn a_missing_handle_renders_the_same_no_such_account_page_as_a_lookup_miss() {
        crate::capabilities::remember_for_test(
            "pages.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut pages = CountingReads::new(alice.clone(), Vec::new());
        pages.handle_error = Some("the handle @nobody@pages.example is not known here".to_owned());

        let pages_miss = super::read_entity_with(
            &pages,
            &test_assets(),
            &reader("viewer@pages.example"),
            false,
            "/accounts/pages.example/nobody",
            None,
        )
        .await;

        let mut legacy = CountingReads::new(alice, Vec::new());
        legacy.account.acct = "alice@legacy.example".to_owned();
        let lookup_miss = super::read_entity_with(
            &legacy,
            &test_assets(),
            &reader("viewer@legacy.example"),
            false,
            "/accounts/legacy.example/nobody",
            None,
        )
        .await;

        assert!(
            pages_miss.is_none(),
            "a 404 from the handle form must fall through to the shell, not paint an empty profile"
        );
        assert!(
            lookup_miss.is_none(),
            "the lookup miss is the same absence the handle form must produce"
        );
    }

    #[tokio::test]
    async fn a_pages_thread_is_one_call_and_paints_the_body_and_a_reply() {
        crate::capabilities::remember_for_test(
            "thread.example",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let alice = test_account("1", "Alice Example", "Writer of things");
        let focal = test_status("10", "The post body", &alice);
        let mut reply = test_status("11", "A reply body", &alice);
        reply.in_reply_to_id = Some("10".to_owned());
        let mut reads = CountingReads::new(alice, vec![focal]);
        reads.context = nodus_client_core::model::Context {
            ancestors: Vec::new(),
            descendants: vec![reply],
        };
        reads.context_next = Some("reply-cursor".to_owned());
        reads.backfill_pending = true;

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@thread.example"),
            false,
            "/status/10",
            None,
        )
        .await
        .expect("the pages thread paints");

        assert_eq!(reads.count(), 1, "one request per post render");
        assert!(html.contains("The post body"), "{html}");
        assert!(html.contains("A reply body"), "{html}");
        assert!(
            html.contains("\"context_next\":\"reply-cursor\""),
            "the thread island carries the older-replies cursor: {html}"
        );
        assert!(
            html.contains("\"backfill_pending\":true"),
            "the thread island carries the origin's pending state: {html}"
        );
    }

    #[tokio::test]
    async fn a_host_without_pages_keeps_the_pre_pages_reads() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let first = test_status("10", "First post body", &alice);
        let reads = CountingReads::new(alice, vec![first]);

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &reader("viewer@legacy.example"),
            false,
            "/accounts/1",
            None,
        )
        .await
        .expect("the pre-pages profile paints");

        assert_eq!(
            reads.count(),
            3,
            "the fallback still reads account, posts and pinned posts"
        );
        assert!(html.contains("Alice Example"), "{html}");
        assert!(html.contains("First post body"), "{html}");
    }

    #[test]
    fn a_public_media_tab_profile_paints_only_media_posts() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut media = test_status("10", "Media post body", &alice);
        media.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: false,
            processing_state: None,
            processing_progress: None,
        }];
        let plain = test_status("11", "Plain post body", &alice);
        let mut alice = alice;
        alice.acct = "alice@pages.example".to_owned();
        let html = super::render_public_account_tab(
            &test_assets(),
            "pages.example",
            "1",
            alice,
            vec![media, plain],
            nodus_web::shared::router::ProfileTab::Media,
        );
        let body = html
            .split("<script id=\"nodus-page\"")
            .next()
            .unwrap_or(&html);

        assert!(body.contains("Media post body"), "{body}");
        assert!(!body.contains("Plain post body"), "{body}");
        assert!(
            body.contains(r#"href="/@alice@pages.example/media""#),
            "{body}"
        );
        let (_, after) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("public media profile must include #nodus-page island");
        let (island, _) = after.split_once("</script>").expect("island closes");
        let parsed: serde_json::Value =
            serde_json::from_str(island).expect("public media profile island is valid JSON");
        assert_eq!(parsed["tab"], "media");
    }

    #[test]
    fn a_public_profile_paints_a_public_account_island_without_relationship() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let first = test_status("10", "First post body", &alice);
        let html =
            super::render_public_account(&test_assets(), "pages.example", "1", alice, vec![first]);

        let (_, after) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("public profile must include #nodus-page island");
        let (island, _) = after
            .split_once("</script>")
            .expect("public profile closes its island");
        let parsed: serde_json::Value =
            serde_json::from_str(island).expect("public profile island is valid JSON");
        assert_eq!(parsed["kind"], "public_account");
        assert_eq!(parsed["host"], "pages.example");
        assert_eq!(parsed["segment"], "1");
        assert_eq!(parsed["tab"], "posts");
        assert!(parsed.get("relationship").is_none(), "{island}");
        assert!(
            parsed["cursor"].is_null(),
            "no cursor defaults to idle: {island}"
        );
        assert_eq!(parsed["backfill_pending"], false);
        assert!(html.contains("First post body"), "{html}");
    }

    #[test]
    fn a_public_profile_island_carries_its_page_cursor_and_pending_state() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let first = test_status("10", "First post body", &alice);
        let html = super::render_public_account_with_web_tab_pinned(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "1",
            alice,
            vec![first],
            None,
            Some("80"),
            true,
            nodus_web::shared::router::ProfileTab::Posts,
        );

        let (_, after) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("public profile island");
        let (island, _) = after.split_once("</script>").expect("island closes");
        let parsed: serde_json::Value =
            serde_json::from_str(island).expect("public profile island is valid JSON");
        assert_eq!(parsed["cursor"], "80");
        assert_eq!(parsed["backfill_pending"], true);

        let at = html.find("Load older posts").expect("older button paints");
        let button_start = html[..at].rfind("<button").expect("button opens");
        let button = &html[button_start..at];
        assert!(
            !button.contains("disabled"),
            "a page cursor arms older-page loading: {button}"
        );
    }

    #[test]
    fn public_profile_paints_pinned_posts_above_the_timeline_without_duplicates() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut pinned = test_status("10", "Pinned public body", &alice);
        pinned.pinned = Some(true);
        let regular = test_status("11", "Regular public body", &alice);
        let html = super::render_public_account_tab_pinned(
            &test_assets(),
            "pages.example",
            "1",
            alice,
            vec![pinned.clone(), regular],
            Some(vec![pinned]),
            None,
            false,
            nodus_web::shared::router::ProfileTab::Posts,
        );
        let body = html
            .split("<script id=\"nodus-page\"")
            .next()
            .unwrap_or(&html);
        let pinned_section = body
            .find("data-profile-pinned")
            .expect("pinned section painted");
        let pinned_text = body
            .find("Pinned public body")
            .expect("pinned status painted");
        let regular_text = body
            .find("Regular public body")
            .expect("regular status painted");
        assert!(pinned_section < pinned_text, "{body}");
        assert!(pinned_text < regular_text, "pinned leads regular: {body}");
        assert_eq!(
            body.matches("Pinned public body").count(),
            1,
            "the pinned status is not repeated in the regular list: {body}"
        );
        let (_, after) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("public profile island");
        let (island, _) = after.split_once("</script>").expect("island closes");
        let parsed: serde_json::Value = serde_json::from_str(island).expect("valid island");
        assert_eq!(parsed["pinned_statuses"][0]["id"], "10");
    }

    #[test]
    fn public_and_signed_in_remote_threads_emit_thread_islands_without_loading_banner() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let focal = test_status("10", "Remote focal body", &alice);
        let ctx = nodus_client_core::model::Context {
            ancestors: Vec::new(),
            descendants: Vec::new(),
        };
        let pub_html = super::render_public_thread(
            &test_assets(),
            "remote.example",
            "route-10",
            focal.clone(),
            ctx.clone(),
        );
        let (_, after) = pub_html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("public thread must include #nodus-page island");
        let (island, _) = after
            .split_once("</script>")
            .expect("public thread closes its island");
        let parsed: serde_json::Value =
            serde_json::from_str(island).expect("public thread island is valid JSON");
        assert_eq!(parsed["kind"], "thread");
        assert_eq!(parsed["host"], "remote.example");
        assert_eq!(parsed["route_id"], "route-10");
        assert!(pub_html.contains("Remote focal body"), "{pub_html}");
        assert!(!pub_html.contains("Loading thread…"), "{pub_html}");

        let signed_html = super::render_signed_in_remote_thread(
            &test_assets(),
            &reader("ada@home.example"),
            false,
            "remote.example",
            "route-10",
            &focal,
            &ctx,
            Some("reply-cursor"),
            true,
            None,
        );
        let (_, after) = signed_html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("signed-in remote thread must include #nodus-page island");
        let (island, _) = after
            .split_once("</script>")
            .expect("signed-in remote thread closes its island");
        let parsed: serde_json::Value =
            serde_json::from_str(island).expect("signed-in remote thread island is valid JSON");
        assert_eq!(parsed["kind"], "thread");
        assert_eq!(parsed["host"], "remote.example");
        assert_eq!(parsed["route_id"], "route-10");
        assert_eq!(parsed["context_next"], "reply-cursor");
        assert_eq!(parsed["backfill_pending"], true);
        assert!(signed_html.contains("Remote focal body"), "{signed_html}");
        assert!(!signed_html.contains("Loading thread…"), "{signed_html}");
    }

    #[test]
    fn a_server_painted_visitor_profile_carries_public_metadata_fields() {
        let mut alice = test_account("1", "Alice Example", "Writer of things");
        alice.fields = vec![
            nodus_client_core::model::ProfileField::new("Blog", "https://example.test")
                .verified_at("2026-01-01T00:00:00Z"),
            nodus_client_core::model::ProfileField::new("Pronouns", "they/them"),
        ];
        let first = test_status("10", "First post body", &alice);

        let profile_html = super::render_account(
            &test_assets(),
            "pages.example",
            false,
            &alice,
            std::slice::from_ref(&first),
            None,
        );
        assert!(profile_html.contains("Alice Example"), "{profile_html}");
        assert!(
            profile_html.contains("https://example.test"),
            "{profile_html}"
        );
        assert!(profile_html.contains("they/them"), "{profile_html}");
        assert!(
            profile_html.contains(r#"aria-label="Verified link""#),
            "{profile_html}"
        );

        let public_html =
            super::render_public_account(&test_assets(), "pages.example", "1", alice, vec![first]);
        assert!(public_html.contains("Alice Example"), "{public_html}");
        assert!(
            public_html.contains("https://example.test"),
            "{public_html}"
        );
        assert!(public_html.contains("they/them"), "{public_html}");
        assert!(
            public_html.contains(r#"aria-label="Verified link""#),
            "{public_html}"
        );
    }

    #[test]
    fn a_public_thread_and_profile_render_preview_cards_and_forwarded_reactions() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut status = test_status("10", "Public post", &alice);
        status.card = Some(nodus_client_core::model::PreviewCard {
            url: "https://example.test/article".to_owned(),
            title: "A page".to_owned(),
            description: "Page description".to_owned(),
            card_type: "link".to_owned(),
            kind: nodus_client_core::model::PreviewCardKind::Link,
            ..nodus_client_core::model::PreviewCard::default()
        });
        status.reactions = vec![nodus_client_core::model::ReactionCount {
            reaction: ":blob:".to_owned(),
            count: 3,
        }];
        status.emojis = vec![nodus_client_core::model::CustomEmoji {
            shortcode: "blob".to_owned(),
            url: "https://cdn.test/blob.png".to_owned(),
            static_url: None,
        }];

        let thread = super::render_public_thread(
            &test_assets(),
            "pages.example",
            "10",
            status.clone(),
            nodus_client_core::model::Context::default(),
        );
        let profile =
            super::render_public_account(&test_assets(), "pages.example", "1", alice, vec![status]);
        for html in [&thread, &profile] {
            assert!(html.contains("data-preview-card"), "{html}");
            assert!(html.contains("A page"), "{html}");
            assert!(
                html.contains("href=\"https://example.test/article\""),
                "{html}"
            );
            assert!(html.contains("aria-label=\":blob: reaction, 3\""), "{html}");
            assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
        }
    }

    #[test]
    fn public_pages_advertise_open_graph_twitter_and_description_metadata() {
        let mut alice = test_account("1", "Alice Example", "Writer &amp; painter");
        alice.acct = "alice@pages.example".to_owned();
        let mut status = test_status("10", "A public post about things", &alice);
        status.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: false,
            processing_state: None,
            processing_progress: None,
        }];
        let thread = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status,
            nodus_client_core::model::Context::default(),
            false,
            true,
            None,
        );
        for needle in [
            "<meta name=\"description\"",
            "<meta property=\"og:title\"",
            "A public post about things",
            "<meta property=\"og:description\"",
            "<meta property=\"og:image\" content=\"https://nodus.test/public-api/image?url=https%3A%2F%2Ffiles.test%2Ffull.png\"",
            "<meta property=\"og:url\" content=\"https://nodus.test/@alice@pages.example/10\"",
            "<meta property=\"og:type\" content=\"article\"",
            "<meta name=\"twitter:card\" content=\"summary_large_image\"",
            "<meta name=\"twitter:image\"",
            "<link rel=\"canonical\" href=\"https://nodus.test/@alice@pages.example/10\"",
        ] {
            assert!(thread.contains(needle), "missing {needle}: {thread}");
        }

        assert!(
            thread.contains("id=\"discord:component-embed\"") && thread.contains("\"type\":12"),
            "a post with media carries a Discord gallery component: {thread}"
        );

        let profile = super::render_public_account_with_web(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "1",
            alice,
            Vec::new(),
        );
        for needle in [
            "<meta name=\"description\" content=\"Writer &amp; painter\"",
            "<meta property=\"og:type\" content=\"profile\"",
            "Alice Example (@alice@pages.example)",
            "<meta property=\"og:title\"",
            "<meta property=\"og:url\" content=\"https://nodus.test/@alice@pages.example\"",
            "<link rel=\"canonical\" href=\"https://nodus.test/@alice@pages.example\"",
        ] {
            assert!(profile.contains(needle), "missing {needle}: {profile}");
        }
        assert!(!profile.contains("&amp;amp;"), "{profile}");
    }

    #[test]
    fn a_discord_preview_carries_author_translation_and_quote() {
        let mut alice = test_account("1", "Alice Example", "bio");
        alice.acct = "alice@pages.example".to_owned();
        alice.avatar = "https://cdn.test/alice.png".to_owned();
        let mut status = test_status("10", "こんにちは", &alice);
        status.url = Some("https://pages.example/@alice@pages.example/10".to_owned());
        status.language = Some("ja".to_owned());

        let mut bob = test_account("2", "Bob & Co", "bio");
        bob.acct = "bob@remote.example".to_owned();
        bob.avatar = "https://cdn.test/bob.png".to_owned();
        let mut quote = test_status("119", "Quoted [text] *_*", &bob);
        quote.url = Some("https://remote.example/@bob/119".to_owned());
        status.quote = Some(Box::new(quote));

        let translation = super::DiscordTranslation {
            content_html: "<p>Hello there</p>".to_owned(),
            source: "ja".to_owned(),
            target: "en".to_owned(),
            provider: "libretranslate".to_owned(),
        };
        let html = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status,
            nodus_client_core::model::Context::default(),
            false,
            true,
            Some(&translation),
        );
        let payload = html
            .split_once("id=\"discord:component-embed\" type=\"application/json\">")
            .expect("discord component embed")
            .1
            .split_once("</script>")
            .expect("component script end")
            .0;
        let value: serde_json::Value =
            serde_json::from_str(payload).expect("component json parses");
        let components = value["component"]["components"]
            .as_array()
            .expect("component list");

        assert_eq!(components[0]["type"], 9);
        assert_eq!(
            components[0]["accessory"]["media"]["url"],
            "https://cdn.test/alice.png"
        );
        let author = components[0]["components"][0]["content"]
            .as_str()
            .expect("author text");
        assert!(
            author.contains("**Alice Example**"),
            "display name renders as bold text: {author}"
        );
        assert!(
            author.contains("-# @alice@pages.example"),
            "handle renders as subtext: {author}"
        );
        assert!(
            !payload.contains("](http"),
            "component text must not contain masked Markdown links: {payload}"
        );

        let translation_component = components
            .iter()
            .find(|component| {
                component["content"]
                    .as_str()
                    .is_some_and(|text| text.contains("Translated from Japanese to English"))
            })
            .expect("translation block");
        let translation_text = translation_component["content"]
            .as_str()
            .expect("translation text");
        assert!(
            translation_text.contains("Translated from Japanese to English · LibreTranslate"),
            "{translation_text}"
        );
        assert!(
            translation_text.contains("> Hello there"),
            "{translation_text}"
        );

        let quote_component = components
            .iter()
            .find(|component| component.to_string().contains("https://cdn.test/bob.png"))
            .expect("quote component with avatar");
        let quote_text = quote_component["components"][0]["content"]
            .as_str()
            .expect("quote text");
        assert!(
            quote_text.contains("> **Bob & Co**"),
            "quote author renders as bold text: {quote_text}"
        );
        assert!(
            quote_text.contains("> -# @bob@remote.example"),
            "quote handle renders as subtext: {quote_text}"
        );
        assert!(quote_text.contains("Quoted"), "{quote_text}");
        assert!(
            !quote_text.contains("](http"),
            "quote text must not contain masked Markdown links: {quote_text}"
        );
    }

    #[test]
    fn discord_preview_sanitizes_language_labels_author_newlines_and_gallery_urls() {
        assert_eq!(super::language_label("ar"), "Arabic");
        assert_eq!(super::language_label("am"), "Amharic");

        let mut alice = test_account("1", "Alice\r\nExample\nLine", "bio");
        alice.acct = "alice@pages.example".to_owned();
        let line = super::discord_author_line(&alice);
        let first_line = line.lines().next().expect("author header line");
        assert_eq!(first_line, "**Alice Example Line**");
        assert_eq!(line.lines().nth(1), Some("-# @alice@pages.example"));
        assert_eq!(line.lines().count(), 2, "{line}");
        assert!(!line.contains("](http"), "{line}");

        let mut status = test_status("10", "Gallery", &alice);
        status.media_attachments = vec![
            nodus_client_core::model::MediaAttachment {
                id: "m-bad".to_owned(),
                kind: nodus_client_core::model::MediaKind::Image,
                url: Some("javascript:alert(1)".to_owned()),
                preview_url: None,
                remote_url: None,
                description: Some("bad alt".to_owned()),
                blurhash: None,
                meta_width: None,
                meta_height: None,
                sensitive: false,
                processing_state: None,
                processing_progress: None,
            },
            nodus_client_core::model::MediaAttachment {
                id: "m-good".to_owned(),
                kind: nodus_client_core::model::MediaKind::Image,
                url: Some("https://files.test/good.png".to_owned()),
                preview_url: None,
                remote_url: None,
                description: Some("good alt".to_owned()),
                blurhash: None,
                meta_width: None,
                meta_height: None,
                sensitive: false,
                processing_state: None,
                processing_progress: None,
            },
        ];
        let html = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status,
            nodus_client_core::model::Context::default(),
            false,
            true,
            None,
        );
        let payload = html
            .split_once("id=\"discord:component-embed\" type=\"application/json\">")
            .expect("discord component embed")
            .1
            .split_once("</script>")
            .expect("component script end")
            .0;
        let value: serde_json::Value =
            serde_json::from_str(payload).expect("component json parses");
        let gallery = value["component"]["components"]
            .as_array()
            .expect("components")
            .iter()
            .find(|component| component["type"] == 12)
            .expect("gallery component");
        let items = gallery["items"].as_array().expect("gallery items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["media"]["url"], "https://files.test/good.png");
        assert_eq!(items[0]["description"], "good alt");
    }

    #[test]
    fn a_sensitive_post_hides_its_media_until_shared_explicitly() {
        let mut alice = test_account("1", "Alice Example", "bio");
        alice.acct = "alice@pages.example".to_owned();
        let mut status = test_status("10", "Sensitive body text", &alice);
        status.sensitive = true;
        status.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: true,
            processing_state: None,
            processing_progress: None,
        }];
        let hidden = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status.clone(),
            nodus_client_core::model::Context::default(),
            false,
            false,
            None,
        );
        assert!(
            !hidden.contains("og:image"),
            "hidden sensitive media must not be advertised: {hidden}"
        );
        assert!(!hidden.contains("discord:component-embed"), "{hidden}");

        let explicit = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status,
            nodus_client_core::model::Context::default(),
            true,
            true,
            None,
        );
        assert!(
            explicit.contains(
                "og:image\" content=\"https://nodus.test/public-api/image?url=https%3A%2F%2Ffiles.test%2Ffull.png\""
            ),
            "{explicit}"
        );
        assert!(explicit.contains("discord:component-embed"), "{explicit}");
        assert!(explicit.contains("Sensitive body text"), "{explicit}");
    }

    #[test]
    fn a_server_painted_zero_post_visitor_profile_is_complete_not_loading() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let html =
            super::render_public_account(&test_assets(), "pages.example", "1", alice, Vec::new());

        assert!(html.contains("Alice Example"), "{html}");
        assert!(html.contains("0 posts"), "{html}");
        assert!(!html.contains("Looking this account up"), "{html}");
    }

    #[test]
    fn public_thread_and_profile_gate_sensitive_media_with_the_shared_grid() {
        let alice = test_account("1", "Alice Example", "Writer of things");
        let mut status = test_status("10", "Sensitive media", &alice);
        status.media_attachments = (0..5)
            .map(|index| nodus_client_core::model::MediaAttachment {
                id: format!("m{index}"),
                kind: nodus_client_core::model::MediaKind::Image,
                url: Some(format!("https://files.test/m{index}.png")),
                preview_url: Some(format!("https://files.test/m{index}-preview.png")),
                remote_url: None,
                description: Some(format!("attachment {index}")),
                blurhash: None,
                meta_width: Some(640),
                meta_height: Some(480),
                sensitive: index == 0,
                processing_state: None,
                processing_progress: None,
            })
            .collect();

        let thread = super::render_public_thread(
            &test_assets(),
            "pages.example",
            "10",
            status.clone(),
            nodus_client_core::model::Context::default(),
        );
        assert!(thread.contains("Sensitive content"), "{thread}");
        assert!(
            thread.contains("Show attachment") && !thread.contains("Show 5 attachments"),
            "a mixed gallery gates only its sensitive tile: {thread}"
        );
        assert_eq!(thread.matches("filter: blur(18px)").count(), 1, "{thread}");
        assert_eq!(
            thread.matches("<li class=\"relative self-start").count(),
            5,
            "the opened public thread shows every attachment: {thread}"
        );
        assert!(!thread.contains("+1"), "{thread}");
        assert!(!thread.contains("more attachments"), "{thread}");

        let profile =
            super::render_public_account(&test_assets(), "pages.example", "1", alice, vec![status]);
        assert!(profile.contains("Sensitive content"), "{profile}");
        assert!(
            profile.contains("Show attachment") && !profile.contains("Show 5 attachments"),
            "the capped profile gallery gates only its sensitive tile: {profile}"
        );
        assert_eq!(
            profile.matches("filter: blur(18px)").count(),
            1,
            "{profile}"
        );
        assert_eq!(
            profile.matches("<li class=\"relative self-start").count(),
            4,
            "{profile}"
        );
        assert!(profile.contains("+1"), "{profile}");
    }

    #[test]
    fn public_thread_and_profile_link_statuses_by_handle() {
        let mut ada = test_account("1", "Ada", "Writer of things");
        ada.acct = "ada".to_owned();
        let local = test_status("10", "Public post", &ada);

        let thread = super::render_public_thread(
            &test_assets(),
            "pages.example",
            "10",
            local.clone(),
            nodus_client_core::model::Context::default(),
        );
        assert!(
            thread.contains("href=\"/@ada@pages.example/10\""),
            "{thread}"
        );
        assert!(thread.contains("href=\"/@ada@pages.example\""), "{thread}");
        assert!(
            !thread.contains("href=\"/status/pages.example/10\""),
            "{thread}"
        );

        let profile =
            super::render_public_account(&test_assets(), "pages.example", "1", ada, vec![local]);
        assert!(
            profile.contains("href=\"/@ada@pages.example/10\""),
            "{profile}"
        );

        let mut bob = test_account("2", "Bob", "Writer of things");
        bob.acct = "bob@remote.example".to_owned();
        let remote = test_status("11", "Remote post", &bob);
        let remote_thread = super::render_public_thread(
            &test_assets(),
            "pages.example",
            "11",
            remote,
            nodus_client_core::model::Context::default(),
        );
        assert!(
            remote_thread.contains("href=\"/@bob@remote.example/11\""),
            "{remote_thread}"
        );
        assert!(
            remote_thread.contains("href=\"/@bob@remote.example\""),
            "{remote_thread}"
        );
        assert!(
            !remote_thread.contains("href=\"/status/remote.example/11\""),
            "{remote_thread}"
        );
    }

    /// The signed-in thread paint must carry the conversation and the reply landing target,
    /// not the public host form: the thread screen reads the runtime's session to decide.
    #[test]
    fn a_signed_in_thread_paint_renders_the_reply_composer_and_its_fragment_target() {
        let assets = test_assets();
        let author = test_account("1", "Alice", "Writer");
        let status = test_status("10", "The post body", &author);
        let mut reply = test_status("11", "A reply body", &author);
        reply.in_reply_to_id = Some("10".to_owned());
        let context = nodus_client_core::model::Context {
            ancestors: Vec::new(),
            descendants: vec![reply],
        };

        let html = super::render_thread_with_style(
            &assets,
            &reader("viewer@thread.example"),
            false,
            &status,
            &context,
            None,
        );

        assert!(!html.contains("Read This Post"), "{html}");
        assert!(html.contains("<p>The post body</p>"), "{html}");
        assert!(html.contains("<p>A reply body</p>"), "{html}");
        assert!(html.contains("id=\"reply\""), "{html}");
        assert!(html.contains("aria-label=\"Write a reply\""), "{html}");
        assert!(html.contains("<textarea"), "{html}");
    }

    /// A shared public thread is read without a session, so it must not draw the reply
    /// composer the signed-in client would mount.
    #[test]
    fn a_public_thread_paint_stays_sessionless() {
        let assets = test_assets();
        let author = test_account("1", "Alice", "Writer");
        let status = test_status("10", "The public body", &author);

        let html = super::render_public_thread(
            &assets,
            "public.example",
            "10",
            status,
            nodus_client_core::model::Context::default(),
        );

        assert!(html.contains("The public body"), "{html}");
        assert!(!html.contains("id=\"reply\""), "{html}");
        assert!(!html.contains("Write a reply"), "{html}");
        assert!(!html.contains("<textarea"), "{html}");
    }

    #[test]
    fn render_thread_and_render_account_emit_nodus_page_islands() {
        let assets = crate::document::Assets {
            script: "/nodus-web.js".to_owned(),
            wasm: "/nodus-web_bg.wasm".to_owned(),
            stylesheet: None,
            stylesheet_css: None,
        };
        let account = nodus_client_core::model::Account {
            id: "1".to_owned(),
            acct: "alice@example.org".to_owned(),
            display_name: "Alice".to_owned(),
            note: "<p>bio</p><img src=x onerror=\"alert(1)\">".to_owned(),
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
            fields: Vec::new(),
            discoverable: None,
            indexable: None,
            noindex: None,
            also_known_as: Vec::new(),
            moved_to: None,
            emojis: Vec::new(),
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        };
        let status = nodus_client_core::model::Status {
            id: "10".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: "<p>hello</p><script>evil()</script>".to_owned(),
            visibility: nodus_client_core::model::Visibility::Public,
            account: account.clone(),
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
        };
        let context = nodus_client_core::model::Context::default();

        let thread_html = super::render_thread(&assets, "me@example.org", false, &status, &context);
        let (_, after_thread) = thread_html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("thread page must include #nodus-page island");
        let (thread_json, _) = after_thread
            .split_once("</script>")
            .expect("closing script");
        let thread_island: serde_json::Value =
            serde_json::from_str(thread_json).expect("valid thread island json");
        assert_eq!(thread_island["kind"], "thread");
        assert_eq!(thread_island["status"]["id"], "10");
        assert!(!thread_json.contains("<script"), "{thread_json}");
        assert!(!thread_json.contains("evil()"), "{thread_json}");

        let account_html = super::render_account(
            &assets,
            "me@example.org",
            false,
            &account,
            std::slice::from_ref(&status),
            Some("cursor-99"),
        );
        let (_, after_account) = account_html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("account page must include #nodus-page island");
        let (account_json, _) = after_account
            .split_once("</script>")
            .expect("closing script");
        let account_island: serde_json::Value =
            serde_json::from_str(account_json).expect("valid account island json");
        assert_eq!(account_island["kind"], "account");
        assert_eq!(account_island["tab"], "posts");
        assert_eq!(account_island["account"]["id"], "1");
        assert_eq!(account_island["cursor"], "cursor-99");
        assert_eq!(account_island["statuses"][0]["id"], "10");
        assert!(!account_json.contains("onerror"), "{account_json}");

        let notifications_html = super::render_notifications(
            &assets,
            "me@example.org",
            false,
            "/notifications",
            "Notifications",
            vec![nodus_client_core::model::Notification {
                id: "n1".to_owned(),
                kind: nodus_client_core::model::NotificationKind::Favourite,
                created_at: "2026-01-01T00:00:00Z".to_owned(),
                account: account.clone(),
                status: Some(status),
            }],
            Some("notif-next-42".to_owned()),
        );
        let (_, after_notif) = notifications_html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("notifications page must include #nodus-page island");
        let (notif_json, _) = after_notif.split_once("</script>").expect("closing script");
        let notif_island: serde_json::Value =
            serde_json::from_str(notif_json).expect("valid notifications island json");
        assert_eq!(notif_island["kind"], "notifications");
        assert_eq!(notif_island["cursor"], "notif-next-42");
        assert!(
            notifications_html.contains("href=\"/@alice/10\""),
            "the notification status link stays bare on the reader's own host: {notifications_html}"
        );

        let conversations_html = super::render_conversations_with_style(
            &assets,
            &reader("me@example.org"),
            false,
            "/messages",
            "Messages",
            vec![nodus_client_core::model::Conversation {
                id: "c1".to_owned(),
                unread: true,
                accounts: vec![account],
                last_status: None,
            }],
            Some("conv-next-77".to_owned()),
            None,
            false,
        );
        let (_, after_conv) = conversations_html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("conversations page must include #nodus-page island");
        let (conv_json, _) = after_conv.split_once("</script>").expect("closing script");
        let conv_island: serde_json::Value =
            serde_json::from_str(conv_json).expect("valid conversations island json");
        assert_eq!(conv_island["kind"], "conversations");
        assert_eq!(conv_island["cursor"], "conv-next-77");
    }

    /// The host the document is painted for is the session's, so a local acct (`"ada"`,
    /// no `@host`) still reaches the pages endpoints of the instance it is signed into.
    #[tokio::test]
    async fn a_local_session_paints_with_its_own_instance_host() {
        crate::capabilities::remember_for_test(
            "local-session.test",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let mut reads = CountingReads::new(test_account("1", "Ada", "Local"), Vec::new());
        reads.relationship = Some(nodus_client_core::model::Relationship {
            id: nodus_client_core::model::LocalId("viewer".to_owned()),
            following: true,
            requested: false,
            followed_by: false,
            blocking: false,
            blocked_by: false,
            muting: false,
            muting_notifications: false,
            domain_blocking: false,
            endorsed: false,
        });

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &session_reader("local-session.test", "ada"),
            false,
            "/accounts/1",
            None,
        )
        .await
        .expect("a local reader still gets the pages profile");

        assert_eq!(reads.page_reads.get(), 1, "the session's host serves pages");
        assert_eq!(
            reads.lookups.get(),
            0,
            "no pre-pages lookup for a local acct"
        );
        assert!(html.contains("Ada"), "{html}");
        let (_, after) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("the profile document carries an island");
        let (island, _) = after.split_once("</script>").expect("closing script");
        let island: serde_json::Value = serde_json::from_str(island).expect("valid island json");
        assert_eq!(island["kind"], "account");
        assert_eq!(island["tab"], "posts");
        assert_eq!(
            island["relationship"]["following"], true,
            "a local session's profile island carries the relationship it read"
        );
    }

    /// A session on a non-default port records `host:port`, while the account's `acct`
    /// names the same instance without the port. A bare `/@name` resolves through the
    /// session's host, and the path's `host:port` still names the reader's own instance.
    #[tokio::test]
    async fn a_bare_handle_on_a_non_default_port_paints_the_local_profile() {
        crate::capabilities::remember_for_test(
            "port-pages.test",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let ada = test_account("1", "Ada", "Local");
        let reads = CountingReads::new(ada.clone(), vec![test_status("10", "First post", &ada)]);

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &session_reader("port-pages.test:18443", "ada@port-pages.test"),
            false,
            "/accounts/port-pages.test:18443/ada",
            None,
        )
        .await
        .expect("the session's own port does not hide its profile");

        assert_eq!(reads.handle_reads.get(), 1, "one handle-shaped page read");
        assert_eq!(
            reads.handles.borrow().first().map(String::as_str),
            Some("ada@port-pages.test"),
            "the read names the instance without the transport port"
        );
        assert!(html.contains("Ada"), "{html}");
    }

    /// A remote handle names its own instance, which is the one that knows the account;
    /// the session's host must not override it.
    #[tokio::test]
    async fn a_remote_handle_paints_with_the_handle_host() {
        crate::capabilities::remember_for_test(
            "remote-handle.test",
            nodus_ui::capabilities::Capabilities::from_published(&[
                nodus_ui::capabilities::Feature::Pages.as_str().to_owned(),
            ]),
        );
        let reads = CountingReads::new(test_account("1", "Alice", "Remote"), Vec::new());

        let html = super::read_entity_with(
            &reads,
            &test_assets(),
            &session_reader("local-session.test", "alice@remote-handle.test"),
            false,
            "/accounts/1",
            None,
        )
        .await
        .expect("the remote handle's instance serves pages");

        assert_eq!(reads.page_reads.get(), 1, "the handle's host serves pages");
        assert_eq!(reads.lookups.get(), 0, "the session's host did not gate it");
        assert!(html.contains("Alice"), "{html}");
    }

    #[test]
    fn public_pages_apply_the_host_rule_to_bare_and_explicit_handles() {
        let mut ada = test_account("1", "Ada", "Writer of things");
        ada.acct = "ada".to_owned();
        let local = test_status("10", "Public post", &ada);

        let same_host = super::render_public_thread_with_web(
            &test_assets(),
            Some("pages.example"),
            "pages.example",
            "10",
            local.clone(),
            nodus_client_core::model::Context::default(),
        );
        assert!(
            same_host.contains("href=\"/@ada\""),
            "a host account is bare: {same_host}"
        );
        assert!(same_host.contains("href=\"/@ada/10\""), "{same_host}");
        assert!(
            !same_host.contains("/@ada@pages.example"),
            "the Nodus host itself is never repeated: {same_host}"
        );

        let other_host = super::render_public_thread_with_web(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            local.clone(),
            nodus_client_core::model::Context::default(),
        );
        assert!(
            other_host.contains("href=\"/@ada@pages.example\""),
            "a source instance different from the Nodus host qualifies its local account: {other_host}"
        );
        assert!(
            other_host.contains("href=\"/@ada@pages.example/10\""),
            "{other_host}"
        );

        let mut bob = test_account("2", "Bob", "Remote");
        bob.acct = "bob@nodus.test".to_owned();
        let remote_host_account = test_status("11", "Host account", &bob);
        let host_account = super::render_public_thread_with_web(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "11",
            remote_host_account,
            nodus_client_core::model::Context::default(),
        );
        assert!(
            host_account.contains("href=\"/@bob\""),
            "an explicit host equal to the Nodus host is written bare: {host_account}"
        );
        assert!(host_account.contains("href=\"/@bob/11\""), "{host_account}");

        let same_host_profile = super::render_public_account_with_web(
            &test_assets(),
            Some("pages.example"),
            "pages.example",
            "1",
            ada.clone(),
            vec![local.clone()],
        );
        assert!(
            same_host_profile.contains("href=\"/@ada/10\""),
            "an unsigned host profile keeps host accounts bare: {same_host_profile}"
        );
        assert!(
            !same_host_profile.contains("/@ada@pages.example"),
            "{same_host_profile}"
        );

        let other_host_profile = super::render_public_account_with_web(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "1",
            ada,
            vec![local],
        );
        assert!(
            other_host_profile.contains("href=\"/@ada@pages.example/10\""),
            "an unsigned profile from another source qualifies its local accounts: {other_host_profile}"
        );

        let mut carol = test_account("3", "Carol", "Remote");
        carol.acct = "carol@other.test".to_owned();
        let remote = test_status("12", "Remote account", &carol);
        let remote_account = super::render_public_thread_with_web(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "12",
            remote,
            nodus_client_core::model::Context::default(),
        );
        assert!(
            remote_account.contains("href=\"/@carol@other.test\""),
            "{remote_account}"
        );
        assert!(
            remote_account.contains("href=\"/@carol@other.test/12\""),
            "{remote_account}"
        );
    }

    #[test]
    fn a_remote_session_writes_its_own_accounts_bare_and_keeps_the_web_host_qualified() {
        let mut ada = test_account("1", "Ada", "Local to the session");
        ada.acct = "ada".to_owned();
        let local = test_status("10", "Session post", &ada);
        let html = super::render_thread_for_web(
            &test_assets(),
            Some("nodus.test"),
            "viewer@remote.test",
            false,
            &local,
            &nodus_client_core::model::Context::default(),
            None,
        );
        assert!(
            html.contains("href=\"/@ada\""),
            "a bare account of the session's instance resolves there and is written bare: {html}"
        );
        assert!(html.contains("href=\"/@ada/10\""), "{html}");

        let mut bob = test_account("2", "Bob", "On the web host");
        bob.acct = "bob@nodus.test".to_owned();
        let host_account = test_status("11", "Host post", &bob);
        let html = super::render_thread_for_web(
            &test_assets(),
            Some("nodus.test"),
            "viewer@remote.test",
            false,
            &host_account,
            &nodus_client_core::model::Context::default(),
            None,
        );
        assert!(
            html.contains("href=\"/@bob@nodus.test\""),
            "an account of the Nodus host keeps that host while the session is on another instance: {html}"
        );
        assert!(html.contains("href=\"/@bob@nodus.test/11\""), "{html}");
    }

    #[test]
    fn a_host_session_thread_keeps_host_accounts_bare() {
        let mut ada = test_account("1", "Ada", "Local");
        ada.acct = "ada".to_owned();
        let local = test_status("10", "Host post", &ada);
        let html = super::render_thread_for_web(
            &test_assets(),
            Some("nodus.test"),
            "viewer@nodus.test",
            false,
            &local,
            &nodus_client_core::model::Context::default(),
            None,
        );
        assert!(html.contains("href=\"/@ada\""), "{html}");
        assert!(html.contains("href=\"/@ada/10\""), "{html}");
        assert!(!html.contains("@ada@nodus.test"), "{html}");
    }

    #[test]
    fn an_opened_signed_in_thread_shows_every_attachment() {
        let alice = test_account("1", "Alice", "Writer");
        let mut status = test_status("10", "Many attachments", &alice);
        status.media_attachments = (0..6)
            .map(|index| nodus_client_core::model::MediaAttachment {
                id: format!("m{index}"),
                kind: nodus_client_core::model::MediaKind::Image,
                url: Some(format!("https://files.test/m{index}.png")),
                preview_url: Some(format!("https://files.test/m{index}-preview.png")),
                remote_url: None,
                description: Some(format!("attachment {index}")),
                blurhash: None,
                meta_width: Some(640),
                meta_height: Some(480),
                sensitive: false,
                processing_state: None,
                processing_progress: None,
            })
            .collect();

        let html = super::render_thread_for_web(
            &test_assets(),
            Some("pages.example"),
            "viewer@pages.example",
            false,
            &status,
            &nodus_client_core::model::Context::default(),
            None,
        );
        assert_eq!(
            html.matches("<li class=\"relative self-start").count(),
            6,
            "the opened status page shows the whole gallery: {html}"
        );
        assert!(!html.contains("+2"), "{html}");
        assert!(!html.contains("more attachments"), "{html}");
    }

    #[test]
    fn public_account_fields_render_account_custom_emojis_without_breaking_escapes() {
        let mut alice = test_account("1", "Ayanepuna", "Writer");
        alice.acct = "ayanepuna@misskey.io".to_owned();
        alice.emojis = vec![
            nodus_client_core::model::CustomEmoji {
                shortcode: "pixiv".to_owned(),
                url: "https://cdn.test/pixiv.png".to_owned(),
                static_url: None,
            },
            nodus_client_core::model::CustomEmoji {
                shortcode: "booth_logo".to_owned(),
                url: "https://cdn.test/booth.png".to_owned(),
                static_url: None,
            },
        ];
        alice.fields = vec![
            nodus_client_core::model::ProfileField::new(":pixiv:", "https://pixiv.net/users/1"),
            nodus_client_core::model::ProfileField::new(":booth_logo:", ":unicode_1d54f_bg_black:"),
            nodus_client_core::model::ProfileField::new("<b>Not markup</b>", "plain :missing:"),
        ];
        let status = test_status("10", "Post", &alice);
        let html = super::render_public_account_with_web(
            &test_assets(),
            Some("nodus.test"),
            "misskey.io",
            "1",
            alice,
            vec![status],
        );
        assert!(
            html.contains("src=\"https://cdn.test/pixiv.png\""),
            "{html}"
        );
        assert!(
            html.contains("src=\"https://cdn.test/booth.png\""),
            "{html}"
        );
        assert!(
            html.contains("href=\"https://pixiv.net/users/1\""),
            "{html}"
        );
        assert!(
            html.contains(":unicode_1d54f_bg_black:"),
            "an unknown shortcode stays as text: {html}"
        );
        assert!(
            !html.contains("<b>Not markup</b>"),
            "field text is escaped, not interpreted as markup: {html}"
        );
        assert!(html.contains("&lt;b&gt;Not markup&lt;/b&gt;"), "{html}");
    }

    /// The reader as sign-in records a Mastodon session: the account id, bare handle, name
    /// and picture the session row carries, plus the instance the session is signed into.
    fn session_account(host: &str) -> crate::document::Reader {
        crate::document::Reader {
            host: host.to_owned(),
            account_id: "1".to_owned(),
            acct: "ada".to_owned(),
            display_name: "Ada Example".to_owned(),
            avatar: "https://cdn.test/ada.png".to_owned(),
        }
    }

    /// A relationship answer with no verb set, so every label reads its base form.
    fn relationship(id: &str) -> nodus_client_core::model::Relationship {
        nodus_client_core::model::Relationship {
            id: nodus_client_core::model::LocalId(id.to_owned()),
            following: false,
            requested: false,
            followed_by: false,
            blocking: false,
            blocked_by: false,
            muting: false,
            muting_notifications: false,
            domain_blocking: false,
            endorsed: false,
        }
    }

    /// SSR paints the reader's own profile the way the client does: no follow, mute or
    /// block verbs, and the one door into Settings. Somebody else's profile keeps the
    /// verbs and has no door. Both decisions are the account screen's own, read from the
    /// runtime's session — so the paint must carry the session's account id, not just its
    /// handle.
    #[test]
    fn the_own_profile_paints_the_settings_door_instead_of_relationship_verbs() {
        let host = "parity-own-profile.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let assets = test_assets();
        let mut ada = test_account("1", "Ada", "bio");
        ada.acct = "ada".to_owned();
        let status = test_status("10", "First post", &ada);
        let reader = session_account(host);

        let own = super::render_account_with_style(
            &assets,
            &reader,
            false,
            &ada,
            Some(&relationship("1")),
            std::slice::from_ref(&status),
            None,
            None,
        );
        assert!(own.contains("data-profile-owner-door"), "{own}");
        assert!(own.contains("href=\"/settings/profile\""), "{own}");
        assert!(!own.contains(">Follow</button>"), "{own}");
        assert!(!own.contains(">Mute</button>"), "{own}");
        assert!(!own.contains(">Block</button>"), "{own}");

        let bob = test_account("2", "Bob", "bio");
        let theirs = super::render_account_with_style(
            &assets,
            &reader,
            false,
            &bob,
            Some(&relationship("2")),
            &[],
            None,
            None,
        );
        assert!(!theirs.contains("data-profile-owner-door"), "{theirs}");
        assert!(theirs.contains(">Follow</button>"), "{theirs}");
        assert!(theirs.contains(">Mute</button>"), "{theirs}");
        assert!(theirs.contains(">Block</button>"), "{theirs}");
    }

    /// A signed-in profile paints through the session's link rule and carries the
    /// reader's capability answer: a local handle stays bare on the session's own host, a
    /// remote handle keeps its instance, and the island is the answer the client's first
    /// render gates on.
    #[test]
    fn the_signed_in_profile_paints_bare_local_links_and_carries_its_capability_answer() {
        let host = "parity-profile-links.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let assets = test_assets();
        let mut ada = test_account("1", "Ada", "bio");
        ada.acct = "ada".to_owned();
        let local = test_status("10", "Local post", &ada);
        let mut remote_author = test_account("2", "Bob", "bio");
        remote_author.acct = "bob@remote.example".to_owned();
        let remote = test_status("11", "Remote post", &remote_author);
        let reader = session_account(host);

        let html = super::render_account_with_style(
            &assets,
            &reader,
            false,
            &ada,
            Some(&relationship("1")),
            &[local, remote],
            None,
            None,
        );
        assert!(html.contains("href=\"/@ada/10\""), "{html}");
        assert!(html.contains("href=\"/@bob@remote.example/11\""), "{html}");
        assert!(!html.contains("/@ada@parity-profile-links.test"), "{html}");

        let (_, after) = html
            .split_once("<script id=\"nodus-page\" type=\"application/json\">")
            .expect("the profile document carries an island");
        let (island, _) = after.split_once("</script>").expect("closing script");
        let island: serde_json::Value = serde_json::from_str(island).expect("valid island json");
        assert!(
            island["capabilities"]["features"].is_array(),
            "the signed-in paint's island must carry the capability answer: {island}"
        );
    }

    /// The shell pages paint the rail card and the viewer's own controls from the session,
    /// not from the handle: the card carries the session's display name and picture, and
    /// the author's menu appears only on statuses the session's account wrote.
    #[test]
    fn the_shell_paint_reads_the_reader_card_and_own_status_menu_from_the_session() {
        let host = "parity-rail.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let assets = test_assets();
        let reader = session_account(host);
        let mut ada = test_account("1", "Ada", "bio");
        ada.acct = "ada".to_owned();
        let mine = test_status("10", "My post", &ada);
        let bob = test_account("2", "Bob", "bio");
        let theirs = test_status("11", "Their post", &bob);

        let own = super::render_saved_with_style(
            &assets,
            &reader,
            false,
            "/saved/favourites",
            false,
            vec![mine.clone(), theirs.clone()],
            None,
            None,
            true,
        );
        assert!(
            own.contains("\"display_name\":\"Ada Example\""),
            "the seed must carry the session's display name: {own}"
        );
        assert!(
            own.contains("\"avatar_url\":\"https://cdn.test/ada.png\""),
            "the seed must carry the session's picture: {own}"
        );
        assert_eq!(
            own.matches("aria-label=\"More actions\"").count(),
            1,
            "only the session's own status carries the author menu: {own}"
        );
        assert!(own.contains("aria-label=\"Copy link\""), "{own}");
        assert!(own.contains("\"capabilities\""), "{own}");

        let mut other = session_account(host);
        other.account_id = "9".to_owned();
        let seen_by_other = super::render_saved_with_style(
            &assets,
            &other,
            false,
            "/saved/favourites",
            false,
            vec![mine, theirs],
            None,
            None,
            true,
        );
        assert!(
            !seen_by_other.contains("aria-label=\"More actions\""),
            "another session must see no author menu: {seen_by_other}"
        );
        assert!(
            seen_by_other.contains("aria-label=\"Copy link\""),
            "{seen_by_other}"
        );
    }

    /// The settings shell of a Mastodon session paints the instance it is signed into:
    /// that protocol's handle is bare, so a paint that parsed the host out of the handle
    /// would show an empty Instance row the browser never shows.
    #[test]
    fn the_settings_shell_paints_the_sessions_own_instance() {
        let host = "parity-settings.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let reader = crate::document::Reader {
            host: host.to_owned(),
            account_id: "2".to_owned(),
            acct: "user".to_owned(),
            display_name: "User".to_owned(),
            avatar: String::new(),
        };
        let html = super::render_unclaimed_with_style(
            &test_assets(),
            &reader,
            false,
            "/settings/account",
            None,
        );
        assert!(
            html.contains(&format!("<dd class=\"truncate\">{host}</dd>")),
            "{html}"
        );
        assert!(html.contains("<dd class=\"truncate\">@user</dd>"), "{html}");
        assert_eq!(
            html.matches(">@user<").count(),
            2,
            "the session card and the accounts card print the same handle: {html}"
        );
    }

    /// The signed-in profile paints the forwarded features through the shared components:
    /// badge and role chips (an `18+` gate keeps its description), profile-field emoji, a
    /// link preview card, forwarded reaction chips and a quote — the same nodes the public
    /// profile and the client mount.
    #[test]
    fn the_signed_in_profile_paints_roles_fields_cards_reactions_and_quote() {
        let host = "parity-features.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let assets = test_assets();
        let mut ada = test_account("1", "Ada", "bio");
        ada.acct = "ada".to_owned();
        ada.emojis = vec![nodus_client_core::model::CustomEmoji {
            shortcode: "blob".to_owned(),
            url: "https://cdn.test/blob.png".to_owned(),
            static_url: None,
        }];
        ada.fields = vec![nodus_client_core::model::ProfileField::new(
            ":blob:",
            "https://example.test",
        )];
        ada.roles = vec![
            nodus_client_core::model::AccountRole {
                name: "18+".to_owned(),
                color: Some("#ff0000".to_owned()),
                icon_url: None,
                icon_blurhash: None,
                description: "Adults only".to_owned(),
                badge: true,
            },
            nodus_client_core::model::AccountRole {
                name: "Moderator".to_owned(),
                color: None,
                icon_url: None,
                icon_blurhash: None,
                description: "Guides the community".to_owned(),
                badge: false,
            },
        ];
        let mut status = test_status("10", "Everything at once", &ada);
        status.card = Some(nodus_client_core::model::PreviewCard {
            url: "https://example.test/article".to_owned(),
            title: "A page".to_owned(),
            description: "Page description".to_owned(),
            card_type: "link".to_owned(),
            kind: nodus_client_core::model::PreviewCardKind::Link,
            ..nodus_client_core::model::PreviewCard::default()
        });
        status.reactions = vec![nodus_client_core::model::ReactionCount {
            reaction: ":blob:".to_owned(),
            count: 3,
        }];
        let mut quoted = test_status("9", "Quoted post", &ada);
        quoted.reactions = Vec::new();
        status.quote = Some(Box::new(quoted));
        let reader = session_account(host);

        let html = super::render_account_with_style(
            &assets,
            &reader,
            false,
            &ada,
            Some(&relationship("1")),
            &[status],
            None,
            None,
        );
        assert!(html.contains("data-profile-badges"), "{html}");
        assert!(html.contains("data-profile-roles"), "{html}");
        assert!(html.contains("aria-label=\"18+: Adults only\""), "{html}");
        assert!(html.contains("--role-color: #ff0000"), "{html}");
        assert!(
            html.contains("aria-label=\"Moderator: Guides the community\""),
            "{html}"
        );
        assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
        assert!(html.contains("data-preview-card"), "{html}");
        assert!(html.contains("A page"), "{html}");
        assert!(html.contains("aria-label=\":blob: reaction, 3\""), "{html}");
        assert!(html.contains("data-reactions=\"forwarded\""), "{html}");
        assert!(html.contains("data-quote"), "{html}");
        assert!(html.contains("Quoted post"), "{html}");
    }

    /// A search paint gates on the reader's capability answer the way the browser's frame
    /// does: an instance that does not publish `search` gets the refusal page, and one
    /// that does gets the results. The answer must be in scope for the route view, which
    /// it was not while the paint ran outside the shell's capability context.
    #[test]
    fn the_search_paint_gates_on_the_readers_capability_answer() {
        let host = "parity-search.test";
        let reader = session_account(host);
        let assets = test_assets();
        let ada = test_account("1", "Ada", "bio");
        let mut results = nodus_client_core::model::SearchResults {
            statuses: vec![test_status("10", "Found post", &ada)],
            ..nodus_client_core::model::SearchResults::default()
        };

        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::from_published(&[]),
        );
        let refused = super::render_search_with_style(
            &assets,
            &reader,
            false,
            "/search",
            "rust",
            &mut results,
            None,
        );
        let (refused_body, _) = refused
            .split_once("<script id=\"nodus-page\"")
            .expect("the search document carries an island");
        assert!(
            refused_body.contains("This instance does not serve a search API."),
            "{refused}"
        );
        assert!(!refused_body.contains("Found post"), "{refused}");

        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::from_published(&["search".to_owned()]),
        );
        let found = super::render_search_with_style(
            &assets,
            &reader,
            false,
            "/search",
            "rust",
            &mut results,
            None,
        );
        let (found_body, _) = found
            .split_once("<script id=\"nodus-page\"")
            .expect("the search document carries an island");
        assert!(found_body.contains("Found post"), "{found}");
        assert!(
            !found_body.contains("Not served by this instance"),
            "{found}"
        );
    }

    /// Signed-in shell, notifications, search and lists paints keep the session's link
    /// rule through the nested `RouteView`: an account on the session's host stays bare and
    /// an account on another instance keeps its host, matching what the browser's own
    /// runtime draws from the same session.
    #[test]
    fn signed_in_pages_keep_local_handles_bare_and_remote_handles_qualified() {
        let host = "parity-session-links.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let assets = test_assets();
        let reader = session_account(host);
        let mut ada = test_account("1", "Ada", "bio");
        ada.acct = "ada".to_owned();
        let local = test_status("10", "Local post", &ada);
        let mut bob = test_account("2", "Bob", "bio");
        bob.acct = "bob@remote.example".to_owned();
        let remote = test_status("11", "Remote post", &bob);
        let local_link = "href=\"/@ada/10\"";
        let remote_link = "href=\"/@bob@remote.example/11\"";
        let qualified_local = format!("/@ada@{host}");

        let shell = super::render_saved_with_style(
            &assets,
            &reader,
            false,
            "/saved/favourites",
            false,
            vec![local.clone(), remote.clone()],
            None,
            None,
            true,
        );
        assert!(shell.contains(local_link), "{shell}");
        assert!(shell.contains(remote_link), "{shell}");
        assert!(!shell.contains(&qualified_local), "{shell}");

        let notifications = super::render_notifications_with_style(
            &assets,
            &reader,
            false,
            "/notifications",
            "Notifications",
            vec![
                nodus_client_core::model::Notification {
                    id: "n1".to_owned(),
                    kind: nodus_client_core::model::NotificationKind::Favourite,
                    created_at: "2026-01-01T00:00:00Z".to_owned(),
                    account: ada.clone(),
                    status: Some(local.clone()),
                },
                nodus_client_core::model::Notification {
                    id: "n2".to_owned(),
                    kind: nodus_client_core::model::NotificationKind::Favourite,
                    created_at: "2026-01-01T00:00:00Z".to_owned(),
                    account: bob.clone(),
                    status: Some(remote.clone()),
                },
            ],
            None,
            None,
            true,
        );
        assert!(notifications.contains(local_link), "{notifications}");
        assert!(notifications.contains(remote_link), "{notifications}");
        assert!(!notifications.contains(&qualified_local), "{notifications}");

        let mut results = nodus_client_core::model::SearchResults {
            accounts: vec![ada.clone(), bob.clone()],
            statuses: vec![local.clone(), remote.clone()],
            ..nodus_client_core::model::SearchResults::default()
        };
        let search = super::render_search_with_style(
            &assets,
            &reader,
            false,
            "/search",
            "rust",
            &mut results,
            None,
        );
        assert!(search.contains(local_link), "{search}");
        assert!(search.contains(remote_link), "{search}");
        assert!(!search.contains(&qualified_local), "{search}");

        let lists = super::render_lists_with_style(
            &assets,
            &reader,
            false,
            "/lists",
            "Lists",
            vec![nodus_client_core::model::List {
                id: "l1".to_owned(),
                title: "Friends".to_owned(),
                replies_policy: "list".to_owned(),
                exclusive: None,
            }],
            None,
            true,
        );
        assert!(lists.contains("href=\"/@ada\""), "{lists}");
        assert!(!lists.contains(&qualified_local), "{lists}");

        let mut remote_reader = reader.clone();
        remote_reader.acct = "bob@remote.example".to_owned();
        let remote_lists = super::render_lists_with_style(
            &assets,
            &remote_reader,
            false,
            "/lists",
            "Lists",
            Vec::new(),
            None,
            true,
        );
        assert!(
            remote_lists.contains("href=\"/@bob@remote.example\""),
            "{remote_lists}"
        );
    }

    /// The hand-painted signed-in shell and error pages gate on the reader's capability
    /// answer, so they seed the same answer into `#nodus-page` for the client's first
    /// render. Public paints keep drawing no island at all.
    #[test]
    fn signed_in_hand_painted_pages_seed_the_capability_island() {
        let host = "parity-handpainted-island.test";
        crate::capabilities::remember_for_test(
            host,
            nodus_ui::capabilities::Capabilities::mastodon(),
        );
        let assets = test_assets();
        let session = session_account(host);
        for (name, html) in [
            (
                "unclaimed",
                super::render_unclaimed_with_style(
                    &assets,
                    &session,
                    false,
                    "/settings/account",
                    None,
                ),
            ),
            (
                "error",
                crate::document::error_with_style(
                    &assets,
                    Some(&session),
                    false,
                    "unavailable",
                    None,
                ),
            ),
        ] {
            let (_, after) = html
                .split_once("<script id=\"nodus-page\" type=\"application/json\">")
                .unwrap_or_else(|| panic!("{name} carries a capability island: {html}"));
            let (island, _) = after
                .split_once("</script>")
                .unwrap_or_else(|| panic!("{name} closes its island: {html}"));
            let island: serde_json::Value =
                serde_json::from_str(island).unwrap_or_else(|_| panic!("{name} valid island"));
            assert!(
                island["capabilities"]["features"].is_array(),
                "{name} island must carry the capability answer: {island}"
            );
        }

        let public_error =
            crate::document::error_with_style(&assets, None, false, "unavailable", None);
        assert!(!public_error.contains("nodus-page"), "{public_error}");
        let public_shell = super::render_unclaimed_with_style(
            &assets,
            &reader("ada"),
            false,
            "/settings/account",
            None,
        );
        assert!(!public_shell.contains("nodus-page"), "{public_shell}");
    }

    #[test]
    fn discord_inline_keeps_underscores_literal_and_still_escapes_markdown() {
        assert_eq!(
            super::discord_inline("Colon_BR *_* [x]"),
            r"Colon_BR \*_\* \[x\]"
        );
        let mut account = test_account("1", "Colon_BR", "bio");
        account.acct = "Colon_BR@misskey.io".to_owned();
        let line = super::discord_author_line(&account);
        assert!(line.contains("**Colon_BR**"), "{line}");
        assert!(line.contains("-# @Colon_BR@misskey.io"), "{line}");
        assert!(
            !line.contains(r"\_"),
            "underscores must not be backslash-escaped: {line}"
        );
        assert!(
            !line.contains("](http"),
            "author line must not contain masked Markdown links: {line}"
        );

        let status = test_status("1", "Hello", &account);
        let html = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "misskey.io",
            "1",
            status,
            nodus_client_core::model::Context::default(),
            false,
            true,
            None,
        );
        let payload = html
            .split_once("id=\"discord:component-embed\" type=\"application/json\">")
            .expect("discord component embed")
            .1
            .split_once("</script>")
            .expect("component script end")
            .0;
        let value: serde_json::Value =
            serde_json::from_str(payload).expect("component json parses");
        let author = value["component"]["components"][0]["content"]
            .as_str()
            .expect("author text");
        assert!(author.contains("**Colon_BR**"), "{author}");
        assert!(author.contains("-# @Colon_BR@misskey.io"), "{author}");
        assert!(!author.contains(r"\_"), "{author}");
        assert!(
            !payload.contains("](https://"),
            "component JSON must not contain masked Markdown links: {payload}"
        );
        assert!(
            html.contains(
                "<meta property=\"og:url\" content=\"https://nodus.test/@Colon_BR@misskey.io/1\""
            ),
            "the post URL stays in Open Graph metadata: {html}"
        );
    }

    #[test]
    fn a_telegram_preview_gets_nodus_url_proxied_media_and_no_discord_component() {
        let mut alice = test_account("1", "Alice Example", "Writer &amp; painter");
        alice.acct = "alice@pages.example".to_owned();
        alice.avatar = "https://files.test/avatar.png".to_owned();
        let mut status = test_status("10", "A public post about things", &alice);
        status.url = Some("https://pages.example/@alice/10".to_owned());
        status.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: false,
            processing_state: None,
            processing_progress: None,
        }];

        let thread = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status.clone(),
            nodus_client_core::model::Context::default(),
            false,
            false,
            None,
        );
        for needle in [
            "<meta property=\"og:title\"",
            "<meta property=\"og:description\" content=\"A public post about things\"",
            "<meta property=\"og:url\" content=\"https://nodus.test/@alice@pages.example/10\"",
            "<link rel=\"canonical\" href=\"https://nodus.test/@alice@pages.example/10\"",
            "<meta property=\"og:image\" content=\"https://nodus.test/public-api/image?url=https%3A%2F%2Ffiles.test%2Ffull.png\"",
        ] {
            assert!(thread.contains(needle), "missing {needle}: {thread}");
        }
        assert!(
            !thread.contains("og:url\" content=\"https://pages.example"),
            "og:url must name Nodus, not the remote instance: {thread}"
        );
        assert!(
            !thread.contains("discord:component-embed"),
            "Telegram must not receive Discord-only payloads: {thread}"
        );

        let profile = super::render_public_account_with_web(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "1",
            alice.clone(),
            Vec::new(),
        );
        for needle in [
            "<meta property=\"og:type\" content=\"profile\"",
            "<meta property=\"og:title\" content=\"Alice Example (@alice@pages.example)\"",
            "<meta property=\"og:url\" content=\"https://nodus.test/@alice@pages.example\"",
            "<link rel=\"canonical\" href=\"https://nodus.test/@alice@pages.example\"",
            "<meta property=\"og:image\" content=\"https://nodus.test/public-api/image?url=https%3A%2F%2Ffiles.test%2Favatar.png\"",
        ] {
            assert!(profile.contains(needle), "missing {needle}: {profile}");
        }
        assert!(!profile.contains("discord:component-embed"), "{profile}");
    }

    #[test]
    fn a_sensitive_telegram_preview_keeps_og_url_and_gates_media_without_discord_payload() {
        let mut alice = test_account("1", "Alice Example", "bio");
        alice.acct = "alice@pages.example".to_owned();
        let mut status = test_status("10", "Sensitive body text", &alice);
        status.sensitive = true;
        status.url = Some("https://pages.example/@alice/10".to_owned());
        status.media_attachments = vec![nodus_client_core::model::MediaAttachment {
            id: "m1".to_owned(),
            kind: nodus_client_core::model::MediaKind::Image,
            url: Some("https://files.test/full.png".to_owned()),
            preview_url: Some("https://files.test/thumb.png".to_owned()),
            remote_url: None,
            description: None,
            blurhash: None,
            meta_width: None,
            meta_height: None,
            sensitive: true,
            processing_state: None,
            processing_progress: None,
        }];

        let hidden = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status.clone(),
            nodus_client_core::model::Context::default(),
            false,
            false,
            None,
        );
        assert!(hidden.contains("Sensitive content"), "{hidden}");
        assert!(
            hidden.contains("og:url\" content=\"https://nodus.test/@alice@pages.example/10\""),
            "{hidden}"
        );
        assert!(!hidden.contains("og:image"), "{hidden}");
        assert!(!hidden.contains("discord:component-embed"), "{hidden}");

        let explicit = super::render_public_thread_with_options(
            &test_assets(),
            Some("nodus.test"),
            "pages.example",
            "10",
            status,
            nodus_client_core::model::Context::default(),
            true,
            false,
            None,
        );
        assert!(
            explicit.contains(
                "og:image\" content=\"https://nodus.test/public-api/image?url=https%3A%2F%2Ffiles.test%2Ffull.png\""
            ),
            "{explicit}"
        );
        assert!(!explicit.contains("discord:component-embed"), "{explicit}");
    }
}
