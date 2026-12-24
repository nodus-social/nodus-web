//! The one action every reader has on a post: a link to it.
//!
//! Split from the footer so the footer stays about the reader's own state (`favourite`,
//! `bookmark`) and this stays about the post's address.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::Status;

use crate::routes::feed::share;
use crate::state::alive::Alive;

/// Copies the post's shareable link.
///
/// The address is the post's in-app handle path on this origin, built from the author's
/// `acct` and the status id so a remote post keeps its server (`/@name@server/{id}`) and
/// a local one stays on this instance (`/@name/{id}`).
///
/// The label changes to "Copied" because a clipboard write is otherwise invisible: the
/// only feedback a silent success gives is that nothing happened.
#[component]
pub(super) fn ShareButton(
    shown: ReadSignal<Status>,
    set_error: WriteSignal<Option<String>>,
) -> impl IntoView {
    let alive = Alive::new();
    let (copied, set_copied) = signal(false);
    let (explicit_copied, set_explicit_copied) = signal(false);
    let links = nodus_ui::links::hosts();

    let plain_links = links.clone();
    let copy = Callback::new(move |()| {
        copy_link(
            shown,
            plain_links.clone(),
            false,
            set_error,
            alive.clone(),
            set_copied,
        );
    });
    let explicit_links = links.clone();
    let copy_explicit = Callback::new(move |()| {
        copy_link(
            shown,
            explicit_links.clone(),
            true,
            set_error,
            alive.clone(),
            set_explicit_copied,
        );
    });

    view! {
        <nodus_ui::status_share::ShareButton
            copied=Signal::derive(move || copied.get())
            on_copy=copy
        />
        <Show when=move || shown.get().sensitive>
            <nodus_ui::status_share::ExplicitShareButton
                copied=Signal::derive(move || explicit_copied.get())
                on_copy=copy_explicit
            />
        </Show>
    }
}

/// Writes one post link (plain or explicit-content) into the clipboard.
fn copy_link(
    shown: ReadSignal<Status>,
    links: nodus_ui::links::LinkHosts,
    explicit: bool,
    set_error: WriteSignal<Option<String>>,
    alive: Alive,
    flag: WriteSignal<bool>,
) {
    let status = shown.get_untracked();
    let acct = status.account.acct;
    let id = status.id;
    let url = status.url;
    spawn_local(async move {
        match share::copy_post_link(&links, &acct, &id, url.as_deref(), explicit).await {
            Ok(()) => {
                set_error.set(None);
                alive.if_alive(|| flag.set(true));
            }
            Err(message) => alive.if_alive(|| set_error.set(Some(message))),
        }
    });
}
